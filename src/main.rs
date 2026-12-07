//! NIRUTODAY: today at a glance for NIRUX, in a teletext look. SMHI
//! weather, Sveriges Radio news (P4 Väst and Ekot by default, local news
//! first), VMA and warnings, the electricity price, the name day, your
//! calendar and, when you turn it on, traffic from Trafikverket.
mod app;
mod calendar;
mod config;
mod icons;
mod ics;
mod keymap;
mod net;
mod play;
mod sources;
mod sun;
mod sv;
mod theme;
mod tz;
mod ui;

// The window toolkit (canvas, font, event loop) comes from NIRUKIT.
use nirukit::{canvas, text};

use sources::Kind;
use std::process::ExitCode;

const HELP: &str = "\
nirutoday            the page (keys: ? in the window)
nirutoday --print    today as text, for a terminal (fetches what is stale)
nirutoday --brief    today in one line of JSON from the cache only, never
                     the network (NIRUPANEL reads it)
nirutoday --version

Settings: ~/.config/nirutoday/config.toml (written with the defaults at the
first start). Cache: ~/.cache/nirutoday/.";

fn print() -> ExitCode {
    let home = theme::config_home();
    let cfg = config::load(&home);
    let now = net::now();
    let today = net::today();
    let mut d = app::from_cache(&cfg);
    // Refresh what is older than its interval, in parallel.
    let stale: Vec<Kind> = Kind::all(&cfg)
        .into_iter()
        .filter(|k| net::cached(&k.key(&cfg, today)).is_none_or(|(_, at)| now - at > k.interval()))
        .collect();
    let handles: Vec<_> = stale
        .into_iter()
        .map(|k| {
            let c = cfg.clone();
            std::thread::spawn(move || (k, app::fetch(k, &c)))
        })
        .collect();
    for h in handles {
        if let Ok((k, r)) = h.join() {
            match r {
                Ok(p) => app::apply(&mut d, p),
                Err(e) if k != Kind::Prices(1) => d.errors.push(format!("{k:?}: {e}")),
                Err(_) => {}
            }
        }
    }
    match app::load_calendar(&cfg) {
        Ok(e) => d.calendar = e,
        Err(e) => d.calendar_note = Some(e),
    }
    let local = sources::local_time;
    println!(
        "NIRUTODAY · {} · v. {} · {}",
        sv::date_long(today),
        sv::week(today),
        cfg.place
    );
    for a in &d.vma {
        println!(
            "VMA{} {} · {}",
            if a.test { " TEST" } else { "" },
            a.area,
            a.text
        );
    }
    if let Some(h) = d.weather.iter().find(|h| h.at > now) {
        println!(
            "Weather  {}, feels {}, wind {} m/s, rain {} mm/h",
            sv::temp(h.temp),
            sv::temp(sources::feels_like(h.temp, h.wind)),
            sv::dec1(h.wind),
            sv::dec1(h.rain)
        );
        for day in sources::days(&d.weather, local)
            .iter()
            .filter(|x| x.date >= today)
            .take(7)
        {
            println!(
                "  {:<10} {:>4} {:>4}  {} mm",
                sv::date_short(day.date),
                sv::temp(day.high),
                sv::temp(day.low),
                sv::dec1(day.rain)
            );
        }
    }
    for w in d
        .warnings
        .iter()
        .filter(|w| w.level > sources::Level::Message)
    {
        println!("Warning  {:?} {} · {}", w.level, w.event, w.area);
    }
    if let Some(day) = &d.day {
        if !day.names.is_empty() {
            println!("Name day {}", sv::and_list(&day.names));
        }
    }
    let s = sun::sun(today, cfg.latitude, cfg.longitude);
    if let (Some(a), Some(b)) = (s.rise, s.set) {
        println!(
            "Sun      {}–{} ({})",
            sv::time(local(a)),
            sv::time(local(b)),
            sv::duration(s.day_minutes)
        );
    }
    if let Some(q) = d.prices[0].iter().find(|q| q.from <= now && now < q.to) {
        println!("Power    {:.0} öre/kWh now ({})", q.ore, cfg.price_area);
    }
    for e in d.calendar.iter().take(6) {
        let when = match e.span {
            ics::Span::AllDay(..) => "all day".to_string(),
            ics::Span::Timed(a, _) => sv::time(local(a)),
        };
        println!("Calendar {when} {}", e.summary);
    }
    for st in ui::stories(&d, &cfg, 0, now).iter().take(8) {
        let src = cfg
            .news
            .get(st.source)
            .map(|n| n.name.as_str())
            .unwrap_or("");
        println!(
            "News     {} {}{} ({src})",
            sv::time(local(st.at)),
            if st.local { "● " } else { "" },
            st.title
        );
    }
    for i in d.traffic.iter().take(5) {
        println!("Traffic  {} · {} · {}", i.road, i.kind, i.place);
    }
    for e in &d.errors {
        eprintln!("nirutoday: {e}");
    }
    ExitCode::SUCCESS
}

/// Today in brief, as JSON, from what is cached: no request is made, so
/// it answers at once and works offline. NIRUPANEL shows it.
fn brief() -> ExitCode {
    let cfg = config::load(&theme::config_home());
    let now = net::now();
    let today = net::today();
    let d = app::from_cache(&cfg);
    let local = sources::local_time;
    let mut v = serde_json::json!({
        "date": sv::date_long(today),
        "week": sv::week(today),
        "place": cfg.place,
        "vma": d.vma.len(),
        "warnings": d.warnings.iter().filter(|w| w.level > sources::Level::Message).count(),
    });
    if let Some(h) = d.weather.iter().find(|h| h.at > now) {
        v["temp"] = sv::temp(h.temp).into();
        v["sky"] = ui::symbol_name(h.symbol).into();
        v["wind"] = sv::dec1(h.wind).into();
    }
    if let Some(day) = sources::days(&d.weather, local)
        .into_iter()
        .find(|x| x.date == today)
    {
        v["high"] = sv::temp(day.high).into();
        v["low"] = sv::temp(day.low).into();
        v["rain"] = sv::dec1(day.rain).into();
    }
    if let Some(day) = d.day.as_ref().filter(|x| !x.names.is_empty()) {
        v["names"] = sv::and_list(&day.names).into();
    }
    let s = sun::sun(today, cfg.latitude, cfg.longitude);
    if let (Some(a), Some(b)) = (s.rise, s.set) {
        v["sunrise"] = sv::time(local(a)).into();
        v["sunset"] = sv::time(local(b)).into();
    }
    if let Some(q) = d.prices[0].iter().find(|q| q.from <= now && now < q.to) {
        v["price"] = format!("{:.0} öre/kWh", q.ore).into();
    }
    let events: Vec<serde_json::Value> = app::cached_calendar(&cfg)
        .iter()
        .filter(|e| match e.span {
            ics::Span::AllDay(..) => true,
            ics::Span::Timed(_, end) => end > now,
        })
        .take(4)
        .map(|e| {
            let when = match e.span {
                ics::Span::AllDay(..) => "all day".to_string(),
                ics::Span::Timed(a, _) => sv::time(local(a)),
            };
            serde_json::json!({ "time": when, "summary": e.summary })
        })
        .collect();
    v["events"] = events.into();
    println!("{v}");
    ExitCode::SUCCESS
}

/// The window: three quarters of the screen, on NIRUKIT's event loop.
fn window(started: std::time::Instant) -> Result<(), String> {
    let (conn, screen) =
        x11rb::connect(None).map_err(|e| format!("cannot open the display: {e}"))?;
    let (sw, sh) = nirukit::x::screen_of(&conn, screen);
    let (sw, sh) = (sw.max(1) as u32, sh.max(1) as u32);
    let size = (
        (sw * 3 / 4).clamp(480, 1600).min(sw) as u16,
        (sh * 3 / 4).clamp(360, 1000).min(sh) as u16,
    );
    let mut a = app::App::new()?;
    let opts = nirukit::shell::Opts {
        title: "NIRUTODAY",
        class: "nirutoday\0NIRUTODAY",
        size,
        pos: (0, 0),
        min: (0, 0),
        kind: nirukit::x::Kind::Normal,
        icon: |_| Vec::new(),
        watch: Vec::new(),
        claim: None,
        conn: Some((conn, screen)),
    };
    nirukit::shell::run(&mut a, opts, started).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let started = std::time::Instant::now();
    nirukit::app::init("nirutoday");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Some("-V" | "--version" | "version") => {
            println!("nirutoday {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("--print" | "-p") => return print(),
        Some("--brief") => return brief(),
        Some(other) => {
            eprintln!("nirutoday: unknown option {other} (see --help)");
            return ExitCode::FAILURE;
        }
        None => {}
    }
    match window(started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nirutoday: {e}");
            ExitCode::FAILURE
        }
    }
}
