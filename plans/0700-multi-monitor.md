# 0700 — Several monitors on real hardware

Status: **later; needs a second monitor.** Split out of `0000-gpui-shell.md` on 2026-12-15, after the first real login of "Plasma (zee)", which had one monitor (DP-7).

## What's covered today

Only in nested sessions: `script/ui-test kwin` runs with 2 outputs at scale 1.25. `tests/ui/outputs.sh` checks one panel per output, and that each panel's menu opens on its own output. zee opens and closes its panel and wallpaper as GPUI reports displays added and removed (`main.rs`). Since 2026-12-15 it also survives having no outputs at all, e.g. during a VT switch (`QuitMode::Explicit`).

Nested outputs are all the same size and scale, never sleep, and are never unplugged.

## To check on real hardware (KWin, then niri)

- A panel and wallpaper on every monitor. Each one is the right size, at the monitor's own scale, including mixed scales (e.g. 1.0 next to 1.5) and a rotated monitor.
- Hotplug: unplug a monitor, then plug it back in. Its panel should go and come back, and the others shouldn't flicker or move.
- Sleep and wake: when the monitors power off (DPMS) and come back, every panel should return. So should zee's state: open popovers, the launcher, notifications.
- Where things open:
  - the launcher (Meta+Space) and the Alt+Tab switcher: which monitor, the focused one or the one with the pointer?
  - notifications: one monitor or all?
  - popovers: always on their own panel's monitor.
- The window list and workspaces: on niri they're per monitor; on KWin, are they the same on every panel?
- A monitor whose display configuration changes (resolution, position) while zee runs: the panel should follow it.

## Done when

All of the above has been checked on KWin and niri with at least two monitors, and whatever was wrong has been fixed or written down. Fixes that a nested session can reproduce get a `tests/ui` scenario.
