//! The window on NIRUKIT's event loop: fetched data from short-lived
//! worker threads (the shell's waker wakes the poll), a refresh plan per
//! source, and a redraw only when something changed or the minute turns. A
//! hidden window (another workspace, a closed scratchpad) fetches only VMA
//! and warnings.
use crate::calendar;
use crate::config::{self, Config};
use crate::keymap::{self, K};
use crate::net;
use crate::sources::{self, Kind};
use crate::theme::{self, Palette};
use crate::ui::{self, Action, Data, Hit, View};
use nirukit::keys::{Help, Keymap};
use nirukit::shell::{self, Frame, KeyEv, Mouse, Redraw, Waker};
use nirukit::text::Text;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub enum Parsed {
    Weather(Vec<sources::Hour>),
    Warnings(Vec<sources::Warning>),
    Vma(Vec<sources::Vma>),
    Kris(Vec<sources::Notice>),
    News(usize, Vec<sources::Story>),
    Prices(u8, Vec<sources::Price>),
    Day(sources::DayInfo),
    Traffic(Vec<sources::Incident>),
}

pub enum Msg {
    Got(Kind, Result<Parsed, String>),
    Calendar(Result<Vec<calendar::Entry>, String>),
    Played(Result<String, String>),
}

/// Parse an answer for `kind`.
pub fn parse(kind: Kind, text: &str, cfg: &Config) -> Result<Parsed, String> {
    Ok(match kind {
        Kind::Weather => Parsed::Weather(sources::parse_weather(text)?),
        Kind::Warnings => Parsed::Warnings(sources::parse_warnings(text, cfg.county)?),
        Kind::Vma => Parsed::Vma(sources::parse_vma(text)?),
        Kind::Kris => Parsed::Kris(sources::parse_kris(text, cfg)?),
        Kind::News(i) => Parsed::News(i, sources::parse_news(text, i, cfg)?),
        Kind::Prices(d) => Parsed::Prices(d, sources::parse_prices(text)?),
        Kind::Day => Parsed::Day(sources::parse_day(text)?),
        Kind::Traffic => Parsed::Traffic(sources::parse_traffic(text)?),
    })
}

/// Fetch and parse one source (worker thread or --print).
pub fn fetch(kind: Kind, cfg: &Config) -> Result<Parsed, String> {
    let today = net::today();
    let key = kind.key(cfg, today);
    let url = kind.url(cfg, today);
    let body = kind.body(cfg);
    let text = net::fetch(&net::Req {
        key: &key,
        url: &url,
        body: body.as_deref(),
    })?;
    parse(kind, &text, cfg)
}

/// Apply parsed data to the page.
pub fn apply(d: &mut Data, p: Parsed) {
    match p {
        Parsed::Weather(v) => d.weather = v,
        Parsed::Warnings(v) => d.warnings = v,
        Parsed::Vma(v) => d.vma = v,
        Parsed::Kris(v) => d.kris = v,
        Parsed::News(i, v) => {
            if d.news.len() <= i {
                d.news.resize(i + 1, Vec::new());
            }
            d.news[i] = v;
        }
        Parsed::Prices(i, v) => d.prices[usize::from(i).min(1)] = v,
        Parsed::Day(v) => d.day = Some(v),
        Parsed::Traffic(v) => {
            d.traffic = v;
            d.traffic_note = None;
        }
    }
}

/// The calendar for today and tomorrow (worker thread or --print).
pub fn load_calendar(cfg: &Config) -> Result<Vec<calendar::Entry>, String> {
    if !cfg.calendar {
        return Ok(Vec::new());
    }
    let feeds = calendar::feeds(&theme::config_home())?;
    if feeds.is_empty() {
        return Err("No calendars (add them to NIRUBAR's calendars.toml)".into());
    }
    let mut all = Vec::new();
    let mut fails = Vec::new();
    for (i, f) in feeds.iter().enumerate() {
        match calendar::events(i, f) {
            Ok(e) => all.push((f.clone(), e)),
            Err(e) => fails.push(e),
        }
    }
    let today = net::today();
    let entries = calendar::entries(&all, today, today + chrono::Duration::days(2));
    if all.is_empty() && !fails.is_empty() {
        return Err(fails.join("; "));
    }
    Ok(entries)
}

/// Today's calendar from the caches only (for `--brief`).
pub fn cached_calendar(cfg: &Config) -> Vec<calendar::Entry> {
    if !cfg.calendar {
        return Vec::new();
    }
    let feeds = calendar::feeds(&theme::config_home()).unwrap_or_default();
    let all: Vec<_> = feeds
        .iter()
        .enumerate()
        .filter_map(|(i, f)| calendar::events_cached(i, f).map(|e| (f.clone(), e)))
        .collect();
    let today = net::today();
    calendar::entries(&all, today, today + chrono::Duration::days(1))
}

/// Data from the cache, for the first paint and offline.
pub fn from_cache(cfg: &Config) -> Data {
    let mut d = Data {
        news: vec![Vec::new(); cfg.news.len()],
        ..Data::default()
    };
    let today = net::today();
    let mut newest = 0;
    for k in Kind::all(cfg) {
        if let Some((text, at)) = net::cached(&k.key(cfg, today)) {
            if let Ok(p) = parse(k, &text, cfg) {
                apply(&mut d, p);
                newest = newest.max(at);
            }
        }
    }
    d.updated = newest;
    d
}

struct Plan {
    next: i64,
    busy: bool,
    fails: u32,
}

pub struct App {
    /// The window size.
    w: i32,
    h: i32,
    /// The NIRUKIT theme the palette and font size were read for.
    theme: Option<nirukit::theme::Theme>,
    /// A configuration file changed: read the palette again.
    reread: bool,
    /// The clock of the frame being painted (the same in every tile).
    frame_now: i64,
    fullscreen: bool,
    want_fullscreen: Option<bool>,
    /// The start: an instant surely past, for "due now".
    born: Instant,
    base_px: f32,
    pal: Palette,
    cfg: Config,
    data: Data,
    view: View,
    hits: Vec<Hit>,
    plan: HashMap<Kind, Plan>,
    calendar_next: i64,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    waker: Waker,
    dirty: bool,
    shown: bool,
    quit: bool,
    minute: i64,
    day: chrono::NaiveDate,
    status_until: i64,
    notified: String,
    /// The keys, and the help overlay drawn from them.
    keymap: Keymap<K>,
    help: Help,
}

fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    use std::os::unix::process::CommandExt;
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let _ = cmd.spawn();
}

fn notify(title: &str, body: &str, critical: bool) {
    let _ = std::process::Command::new("notify-send")
        .args([
            "-a",
            "NIRUTODAY",
            "-u",
            if critical { "critical" } else { "normal" },
            title,
            body,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|mut c| std::thread::spawn(move || c.wait()));
}

impl App {
    pub fn new() -> Result<Self, String> {
        let home = theme::config_home();
        config::ensure_example(&home);
        let cfg = config::load(&home);
        let mut data = from_cache(&cfg);
        data.errors.extend(cfg.problems.iter().cloned());
        let (tx, rx) = channel();
        let now = net::now();
        let plan = Kind::all(&cfg)
            .into_iter()
            .map(|k| {
                (
                    k,
                    Plan {
                        next: now,
                        busy: false,
                        fails: 0,
                    },
                )
            })
            .collect();
        Ok(Self {
            w: 1,
            h: 1,
            theme: None,
            reread: false,
            frame_now: now,
            fullscreen: false,
            want_fullscreen: None,
            born: Instant::now(),
            base_px: 15.0,
            pal: Palette::default(),
            cfg,
            data,
            view: View::default(),
            hits: Vec::new(),
            plan,
            calendar_next: now,
            tx,
            rx,
            waker: shell::waker(),
            dirty: true,
            shown: true,
            quit: false,
            minute: now / 60,
            day: net::today(),
            status_until: 0,
            notified: net::read_state("notified"),
            keymap: keymap::table(),
            help: Help::default(),
        })
    }

    fn status(&mut self, s: String) {
        self.view.status = Some(s);
        self.status_until = net::now() + 6;
        self.dirty = true;
    }

    fn start_fetches(&mut self) {
        let now = net::now();
        let hour = net::local_now()
            .format("%H")
            .to_string()
            .parse::<u32>()
            .unwrap_or(0);
        for (k, p) in self.plan.iter_mut() {
            if p.busy || p.next > now || (!self.shown && !k.while_hidden()) {
                continue;
            }
            // Tomorrow's prices come out around 13:00.
            if *k == Kind::Prices(1) && (hour < 13 || !self.data.prices[1].is_empty()) {
                p.next = now + 900;
                continue;
            }
            p.busy = true;
            let (k, cfg, tx, w) = (*k, self.cfg.clone(), self.tx.clone(), self.waker);
            std::thread::spawn(move || {
                let r = fetch(k, &cfg);
                let _ = tx.send(Msg::Got(k, r));
                w.wake();
            });
        }
        if self.shown && self.cfg.calendar && self.calendar_next <= now {
            self.calendar_next = now + 900;
            let (cfg, tx, w) = (self.cfg.clone(), self.tx.clone(), self.waker);
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Calendar(load_calendar(&cfg)));
                w.wake();
            });
        }
    }

    fn received(&mut self, m: Msg) {
        let now = net::now();
        match m {
            Msg::Got(k, r) => {
                let interval = k.interval();
                let p = self.plan.entry(k).or_insert(Plan {
                    next: now,
                    busy: false,
                    fails: 0,
                });
                p.busy = false;
                match r {
                    Ok(parsed) => {
                        p.fails = 0;
                        p.next = now + interval;
                        apply(&mut self.data, parsed);
                        self.data.updated = now;
                        let label = format!("{k:?}");
                        self.data.errors.retain(|e| !e.starts_with(&label));
                        if matches!(k, Kind::Vma | Kind::Warnings) {
                            self.notify_new();
                        }
                    }
                    Err(e) => {
                        p.fails += 1;
                        p.next = now + (60i64 << p.fails.min(4)).min(interval);
                        // Tomorrow's prices not out yet: not an error.
                        if k != Kind::Prices(1) {
                            let label = format!("{k:?}");
                            self.data.errors.retain(|x| !x.starts_with(&label));
                            if k == Kind::Traffic {
                                self.data.traffic_note = Some(e.clone());
                            }
                            self.data.errors.push(format!("{label}: {e}"));
                        }
                    }
                }
            }
            Msg::Calendar(r) => match r {
                Ok(e) => {
                    self.data.calendar = e;
                    self.data.calendar_note = None;
                }
                Err(e) => self.data.calendar_note = Some(e),
            },
            Msg::Played(r) => match r {
                Ok(s) => self.status(s),
                Err(e) => self.status(nirukit::look::could_not("listen", &e)),
            },
        }
        self.dirty = true;
    }

    /// A notice for each new real VMA and orange or red warning, once.
    fn notify_new(&mut self) {
        if !self.cfg.notify {
            return;
        }
        let mut new = Vec::new();
        for a in self.data.vma.iter().filter(|a| !a.test) {
            if !self.notified.lines().any(|l| l == a.id) {
                notify(&format!("VMA · {}", a.area), &a.text, true);
                new.push(a.id.clone());
            }
        }
        for w in self
            .data
            .warnings
            .iter()
            .filter(|w| w.level >= sources::Level::Orange)
        {
            if !self.notified.lines().any(|l| l == w.id) {
                notify(
                    &format!("SMHI: {} · {}", w.event, w.area),
                    &w.text,
                    w.level == sources::Level::Red,
                );
                new.push(w.id.clone());
            }
        }
        if !new.is_empty() {
            let mut lines: Vec<&str> = self.notified.lines().collect();
            lines.extend(new.iter().map(String::as_str));
            let keep = lines.len().saturating_sub(200);
            self.notified = lines[keep..].join("\n");
            net::write_state("notified", &self.notified);
        }
    }

    fn listen(&mut self, i: usize) {
        let Some(src) = self.cfg.news.get(i).cloned() else {
            return;
        };
        let (tx, w) = (self.tx.clone(), self.waker);
        self.status(format!("{}: starting…", src.name));
        std::thread::spawn(move || {
            let r = if src.channel != 0 {
                crate::play::play(
                    &format!(
                        "https://www.sverigesradio.se/topsy/direkt/srapi/{}.mp3",
                        src.channel
                    ),
                    &format!("{} live", src.name),
                )
            } else {
                let key = format!("sr-latest-{}.json", src.latest);
                let url = format!(
                    "https://api.sr.se/api/v2/episodes/index?programid={}&format=json&size=1",
                    src.latest
                );
                net::fetch(&net::Req {
                    key: &key,
                    url: &url,
                    body: None,
                })
                .ok()
                .and_then(|t| sources::parse_latest_episode(&t))
                .ok_or_else(|| "the newest broadcast could not be found".to_string())
                .and_then(|(title, url)| crate::play::play(&url, &title))
            };
            let _ = tx.send(Msg::Played(r));
            w.wake();
        });
    }

    fn refresh_all(&mut self) {
        let now = net::now();
        for p in self.plan.values_mut() {
            p.next = now;
            p.fails = 0;
        }
        self.calendar_next = now;
        self.status("Refreshing…".into());
    }

    fn act(&mut self, a: Action) {
        match a {
            Action::Open(u) => open_url(&u),
            Action::Listen(i) => self.listen(i),
            Action::Tab(t) => {
                self.view.tab = t;
                self.view.selected = 0;
            }
            Action::Story(i) => {
                if self.view.selected == i {
                    self.open_selected();
                } else {
                    self.view.selected = i;
                }
            }
            Action::Refresh => self.refresh_all(),
            Action::Tomorrow => self.view.tomorrow = !self.view.tomorrow,
            Action::Help => self.help.toggle(),
        }
        self.dirty = true;
    }

    fn open_selected(&mut self) {
        let list = ui::stories(&self.data, &self.cfg, self.view.tab, net::now());
        if let Some(s) = list.get(self.view.selected) {
            open_url(&s.link.clone());
        }
    }

    fn story_count(&self) -> usize {
        ui::stories(&self.data, &self.cfg, self.view.tab, net::now()).len()
    }

    fn scroll(&mut self, by: i32) {
        self.view.scroll = (self.view.scroll + by).clamp(0, self.view.overflow.max(0));
        self.dirty = true;
    }

    /// The scroll position as the last frame left it (a smaller window or
    /// zoom has less to scroll).
    fn settle_scroll(&mut self) {
        self.view.scroll = self.view.scroll.min(self.view.overflow);
    }

    fn key_press(&mut self, k: &KeyEv) {
        self.settle_scroll();
        // The help overlay holds every key while it is open.
        if self.help.key(k) {
            self.dirty = true;
            return;
        }
        let tabs = ui::tab_names(&self.cfg).len();
        let Some(a) = keymap::lookup(&self.keymap, k) else {
            return;
        };
        match a {
            K::Help => self.help.show(),
            // Esc closes the top layer; with no layer open, the window.
            K::Close | K::Quit => self.quit = true,
            K::Refresh => self.refresh_all(),
            K::NextTab => {
                self.view.tab = (self.view.tab + 1) % tabs;
                self.view.selected = 0;
            }
            K::PrevTab => {
                self.view.tab = (self.view.tab + tabs - 1) % tabs;
                self.view.selected = 0;
            }
            K::Next => {
                self.view.selected =
                    (self.view.selected + 1).min(self.story_count().saturating_sub(1))
            }
            K::Prev => self.view.selected = self.view.selected.saturating_sub(1),
            K::Open => self.open_selected(),
            K::Listen => {
                if let Some(i) = ui::listen_source(&self.cfg, self.view.tab) {
                    self.listen(i);
                }
            }
            K::Tomorrow => self.view.tomorrow = !self.view.tomorrow,
            K::PageDown => self.scroll(self.view.rows_per_page - 2),
            K::PageUp => self.scroll(-(self.view.rows_per_page - 2)),
            K::Top => self.scroll(-10_000),
            K::Bottom => self.scroll(10_000),
            K::Larger => self.view.zoom = (self.view.zoom + 1).min(8),
            K::Smaller => self.view.zoom = (self.view.zoom - 1).max(-5),
            K::Normal => self.view.zoom = 0,
            K::Fullscreen => {
                self.fullscreen = !self.fullscreen;
                self.want_fullscreen = Some(self.fullscreen);
            }
            K::Jump => {
                // 1-6: jump down the page in one column; harmless in wide ones.
                let n = k.ch.and_then(|c| c.to_digit(10)).unwrap_or(1) as i32;
                let target = (n - 1) * 12;
                self.view.scroll = target.min(self.view.overflow);
            }
        }
        self.dirty = true;
    }

    fn press(&mut self, px: i32, py: i32, button: u8) {
        self.settle_scroll();
        match button {
            1 => {
                if let Some(h) = self.hits.iter().rev().find(|h| h.r.contains(px, py)) {
                    let a = h.a.clone();
                    self.act(a);
                }
            }
            4 => {
                if self.view.overflow > 0 {
                    self.scroll(-3)
                } else {
                    self.view.selected = self.view.selected.saturating_sub(1);
                    self.dirty = true;
                }
            }
            5 => {
                if self.view.overflow > 0 {
                    self.scroll(3)
                } else {
                    self.view.selected =
                        (self.view.selected + 1).min(self.story_count().saturating_sub(1));
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    /// A full redraw when something changed.
    fn redraw(&mut self) -> Redraw {
        if std::mem::take(&mut self.dirty) {
            Redraw::Full
        } else {
            Redraw::None
        }
    }

    fn tick_now(&mut self) {
        let now = net::now();
        if now / 60 != self.minute {
            self.minute = now / 60;
            self.dirty = true;
        }
        let today = net::today();
        if today != self.day {
            // A new day: new prices, name day and calendar.
            self.day = today;
            self.data.prices = [std::mem::take(&mut self.data.prices[1]), Vec::new()];
            self.data.day = None;
            for k in [Kind::Day, Kind::Prices(0), Kind::Prices(1)] {
                if let Some(p) = self.plan.get_mut(&k) {
                    p.next = now;
                }
            }
            self.calendar_next = now;
        }
        if self.view.status.is_some() && now >= self.status_until {
            self.view.status = None;
            self.dirty = true;
        }
        self.start_fetches();
    }

    /// When the minute turns, a fetch is due or the status line expires.
    fn next_due(&self) -> Instant {
        let now_ms = net::now_ms();
        let now = now_ms.div_euclid(1000);
        let mut ms = 60_000 - now_ms.rem_euclid(60_000);
        if let Some(fetch) = self
            .plan
            .iter()
            .filter(|(k, p)| !p.busy && (self.shown || k.while_hidden()))
            .map(|(_, p)| p.next - now)
            .min()
        {
            ms = ms.min(fetch.max(0) * 1000);
        }
        if self.view.status.is_some() {
            ms = ms.min((self.status_until - now).max(0) * 1000);
        }
        if ms <= 0 {
            // Due now: an instant already past, so the shell's "is it
            // time" check (made a moment before asking) says yes.
            return self.born;
        }
        Instant::now() + Duration::from_millis(ms as u64)
    }
}

impl shell::App for App {
    fn paint(&mut self, f: &mut Frame) {
        self.hits = ui::draw(
            f.cv,
            (self.w, self.h),
            f.text,
            // HiDPI: the suite's scale (1 on a normal screen, so nothing
            // changes there).
            self.base_px * nirukit::look::scale(),
            self.pal,
            &self.data,
            &self.cfg,
            &mut self.view,
            self.frame_now,
        );
        let area = nirukit::canvas::Rect::new(0, 0, self.w, self.h);
        self.help.paint(f, area, "NIRUTODAY keys", &self.keymap);
    }

    fn dirty(&mut self, _out: &mut Vec<nirukit::canvas::Rect>) {}

    fn resize(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
    }

    fn prepare(&mut self, _text: &mut Text, theme: &nirukit::theme::Theme) {
        if self.reread || self.theme.as_ref() != Some(theme) {
            self.reread = false;
            let home = theme::config_home();
            self.pal = theme::load(&home, &theme.name);
            self.base_px = theme::configured_font_size(&home)
                .map(|s| s * 1.15)
                .unwrap_or(15.0);
            self.theme = Some(theme.clone());
        }
        self.settle_scroll();
        self.frame_now = net::now();
    }

    fn key(&mut self, k: &KeyEv) -> Redraw {
        self.key_press(k);
        self.redraw()
    }

    fn mouse(&mut self, m: Mouse) -> Redraw {
        // The help overlay: the wheel scrolls it, a click outside closes it.
        if self.help.open {
            if matches!(m, Mouse::Press { .. }) {
                self.help.mouse(m);
                self.dirty = true;
            }
            return self.redraw();
        }
        if let Mouse::Press { x, y, button } = m {
            self.press(x, y, button);
        }
        self.redraw()
    }

    fn poll(&mut self) -> Redraw {
        while let Ok(m) = self.rx.try_recv() {
            self.received(m);
        }
        self.redraw()
    }

    fn next_tick(&self) -> Option<Instant> {
        Some(self.next_due())
    }

    fn tick(&mut self) -> Redraw {
        self.tick_now();
        self.redraw()
    }

    fn visible(&mut self, v: bool) {
        let was = self.shown;
        self.shown = v;
        if v && !was {
            self.dirty = true;
        }
    }

    fn title(&self) -> &str {
        "NIRUTODAY"
    }

    fn wants_quit(&self) -> bool {
        self.quit
    }

    fn take_fullscreen(&mut self) -> Option<bool> {
        self.want_fullscreen.take()
    }

    fn files_changed(&mut self) -> Redraw {
        // A user theme file or appearance.toml may change only colours
        // NIRUTODAY reads itself.
        self.reread = true;
        Redraw::Full
    }
}
