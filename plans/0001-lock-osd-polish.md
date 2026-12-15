# 0001 — Lock screen, OSDs, desktop, polish (formerly 0000 Phase 4)

Status: **next.** Moved out of `0000-gpui-shell.md` on 2026-12-15. Phases 0–3 of 0000 are done.
Related: `0300-notifications.md` (notifications, also this phase), `0500-settings.md`, `0100-system-tray.md` §4 (shared service state for OSDs and tray).

Order: the first-login check of the zee session (0000 Phase 1) comes first, because everything here is most useful once zee is the shell day to day. Then 1 → 2, while 3–6 can go in any order.

## 1. Theme-token export (prerequisite for 2)

Zed theme → a flat token file (colors, radii, spacing, fonts) that non-GPUI parts read: the KWin QML lock screen, the QML overview (`0003`), niri's config (focus ring, borders), and the unaccepted QML Alt-Tab (`0400`). Generate it from the same theme zee renders with, so they can't drift. Format: JSON plus a QML singleton generated from it.

## 2. Lock screen, per compositor

Decided 2026-12-14, after Phase 0 found that KWin 6.8 doesn't offer `ext-session-lock-v1`:
- **KWin:** a **QML lock screen** for KWin's own locker (`kscreenlocker`), shipped as the lock-screen part of a Plasma look-and-feel package (`contents/lockscreen/LockScreen.qml`), themed from the token export. KWin keeps the locking, authentication (PAM) and multi-monitor coverage; we only supply the visuals.
- **niri:** GPUI on `ext-session-lock-v1`. Patch it into our GPUI fork and try to get it merged upstream (`0002`). Authentication via PAM is on us here.
- Keep the two looking alike: same layout, same tokens. The lock screen is a per-compositor plug-in point, like the overview.

## 3. OSDs and media keys

- Volume and brightness OSDs: an overlay layer surface, Zed-styled, on the focused output.
- **Volume keys:** in Plasma, plasma-pa inside plasmashell handles them, so a zee session has none until zee does. zee needs a PipeWire/Pulse volume service (shared with the tray's sound applet, `0100`) and KWin shortcuts for the media keys (add them to `session/zee-shortcuts.js`; on niri, `binds` calling `zee msg`).
- **Brightness:** PowerDevil still handles the keys in a zee session; show an OSD from its D-Bus signals (`org.kde.Solid.PowerManagement.Actions.BrightnessControl` `brightnessChanged`). On niri, brightness and its keys are ours (see `0100`).

## 4. Desktop background

plasmashell draws the wallpaper, so a zee session has a bare background. Add a background layer surface per output (image from settings; a solid theme color by default). Keep it cheap: draw once, redraw on output or setting changes only.

## 5. Power menu

Lock, log out, suspend, reboot, power off. KWin session: through ksmserver/logind (`org.kde.Shutdown`, `org.freedesktop.login1`); niri: logind plus `niri msg action quit`. Probably a tray item or a panel button with a popover.

## 6. Settings and polish

- Settings for theme and density, plus what `0500-settings.md` collects.
- Typography: IBM Plex Sans looks poor at large sizes (user feedback, 2026-12-15); try other weights or sizes, or a different large-text face, without changing the system fonts used elsewhere.
- Check with a real niri (TTY): gamma Night Light, keyboard navigation in panel popovers, holding Alt in the switcher (0000 Phase 3).
- Window-list check mark on niri: while a popover is open niri reports no focused window, so no row is marked (the button already falls back to the most recently focused window).
