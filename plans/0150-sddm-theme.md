# 0150 — Login screen: an SDDM theme in zee's look

Status: **open** (decided 2026-12-15; split out of [`0007-theme-sync.md`](0007-theme-sync.md) on 2026-12-16).
Follows: [`0001-lock-osd-polish.md`](0001-lock-osd-polish.md) §1 (theme-token export) and §2 (KWin QML lock screen).

## Goal

The display manager is shared by every session (Zee (niri), Zee (KWin), Plasma…). Today this machine runs SDDM 0.21 with its Qt 6 greeter (`sddm-greeter-qt6`) and Breeze's theme (`plasma-desktop`). Ship an SDDM theme styled like zee, with a session picker.

## Design

- **QML theme reusing the lock screen's pieces** (`plasma/session/shell/contents/lockscreen/`) and its exported tokens (`zee export-theme`): clock (Lilex Light), date, a card with the user, password and a **session picker** (where you choose Zee (niri), Zee (KWin), Plasma…), plus power buttons.
- Uses SDDM's own API (`sddm.login()`, `userModel`, `sessionModel`) instead of kscreenlocker's.
- **No user wallpaper before login:** a plain background in `background`, or a fixed image shipped with the theme.
- **Installation (needs root):** the theme goes in `/usr/share/sddm/themes/zee/` (the `sddm` user reads it), selected by `/etc/sddm.conf.d/zee.conf` (`[Theme] Current=zee`). The installer prints the `sudo` commands; packaging ([`0250-packaging.md`](0250-packaging.md)) can later install it directly as a system package.

## Testing

- `sddm-greeter-qt6 --test-mode --theme DIR` runs a theme as an ordinary window, so `tests/ui/` can run and screenshot it in nested KWin and niri like the lock-screen preview (no real login is attempted in test mode).

## Done when

- SDDM shows zee's login screen, with a session picker, checked in test mode by `tests/ui/`.
