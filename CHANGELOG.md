# Changelog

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
