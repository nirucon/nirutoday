# Changelog

## 0.4.1 (2026-12-13)

- Fix: a news item with an `&` near curly quotes (or any other character of
  more than one byte) crashed the app at start ("end byte index 12 is not a
  char boundary"). The entity decoder now looks for the `;` byte by byte.

## 0.4.0 (2026-12-12)

Nirufont via NIRUKIT 0.11.0; old fonts remain the fallback. The text is
drawn in Nirufont Mono (NIRUKIT's font pattern: Nirufont Mono,
JetBrainsMono Nerd Font, JetBrains Mono, DejaVu Sans Mono) when Nirufont
is installed; without it the app looks as before. A `font_path` the user
set still wins.

- The all-clear mark of the warnings and traffic panels is the Nirufont
  check icon, else the old check mark.

## 0.3.0 (2026-12-07)

The suite's key standard and look from NIRUKIT 0.6.0 (`nirukit::keys`,
`nirukit::look`); needs NIRUKIT 0.6.0.

- `?` and `F1` open the suite's help overlay with every key, drawn from the
  same key table the keys are dispatched from (it replaces the teletext
  KEYS box, which had drifted: it did not list `1` to `6`). `Esc`, `?`,
  `F1`, `q` or a click outside closes it; the wheel and the arrow keys
  scroll it in a small window. The `? keys` hint in the footer still opens
  it with a click.
- `Ctrl+Q` and `Ctrl+W` quit. `Esc` closes the help first, then the window,
  as before; `q` still quits.
- All earlier keys keep working (`R`, `F5`, `J`, `K`, `L`, `T`, `F`, `F11`,
  `+`, `=`, `-`, `0`, `1` to `6`, the keypad's `+`, `-` and Enter, upper
  and lower case). Ctrl or Alt with the page letters (`R`, `J`, `K`, `L`,
  `T`, `F`) and Ctrl with `+`, `=`, `-` and `0` still act as the bare key
  (hidden from the help), so `Ctrl+F` still toggles full screen.
- HiDPI: the page's text follows the suite's scale (`NIRU_UI_SCALE`,
  `ui_scale` in `~/.config/niruwm/appearance.toml`, else `Xft.dpi`); at
  scale 1 nothing changes.
- Listen that fails reads "Could not listen: REASON".

## 0.2.0

- Built on NIRUKIT (the shared X11 toolkit of the NIRUX apps): its font,
  theme, canvas and event loop replace NIRUTODAY's own copies, and the page
  is drawn tile by tile into shared memory. Same look: the golden images
  (24 views, three themes) match the 0.1.1 page pixel for pixel.
- Faster and lighter: the first frame comes after about 7 ms instead of
  20 ms, the page at full size after about 10 ms, and the window uses
  7 MB of memory instead of 14 MB (1920x1056, measured in a private Xvfb).
- The theme also follows a change of `~/.config/niruwm` while NIRUTODAY
  runs, as the other NIRUKIT apps do; `?` now closes the key help, as the
  help says (the Shift key used to close it first, so it opened again).
- `NIRUTODAY_NOW=SECONDS` stops the clock, for tests and golden images.

## 0.1.1 (2026-11-25)

- `nirutoday --brief`: today as one line of JSON (date, week, weather now and
  the day's high and low, warnings, VMA, name day, sunrise and sunset, the
  price now and today's events) from the cache only, without the network.
  NIRUPANEL's Today module shows it.

## 0.1.0 (2026-11-24)

- First release: weather from SMHI, news from Sveriges Radio (P4 Väst and
  Ekot, local news first), VMA, SMHI warnings and Krisinformation, the
  electricity price per hour, name day, sunrise and sunset, today's calendar
  events and optional traffic from Trafikverket, in a teletext look that
  follows the NIRU theme.
- Listen plays P4 Väst live or Ekot's newest broadcast in NIRUAMP.
- Notices for a new VMA or an orange or red warning, once each.
- `nirutoday --print` for a terminal.
