# 0001 — Lock screen, OSDs, desktop, polish (formerly 0000 Phase 4)

Status: **next.** Moved out of `0000-gpui-shell.md` on 2026-12-15. Phases 0–3 of 0000 are done.
Related: `0300-notifications.md` (notifications: core done 2026-12-15), `0500-settings.md`, `0100-system-tray.md` §4 (shared service state for OSDs and tray).

Order (2026-12-15): the first login of the zee session is done (0000 Phase 1). `0003` §1 (title bars hidden when maximized) goes first, then 1 → 2. §2 ships together with `0003` §2's Zed look, in one look-and-feel package. 3, 5 and 6 can go in any order. §4 is done.

## 1. Theme-token export (prerequisite for 2) — done (2026-12-15)

Built:
- **The command:** `zee export-theme DIR` (`crates/shell/src/theme_export.rs`). `script/install-session` runs it into `~/.local/share/zee/theme/`.
- **The files:** `tokens.json` (colors as `#rrggbbaa`, sizes in logical px), plus `Tokens.qml` and `qmldir`, a QML singleton (`import "<dir>"`, then `Tokens.background`; colors as QML's `#aarrggbb`).
- **The tokens:**
  - about 25 named colors: surfaces, borders, text, icons, interactive elements and status;
  - the UI and mono fonts (family and size);
  - the radii (2 / 6 / 8 px);
  - the spacing steps;
  - the panel height;
  - a `version`, bumped only when a token is renamed or removed.
- **Where they come from:** the theme comes from the same registry `theme::init` builds, and the fonts and panel height from zee's own constants, so the files can't drift from what zee draws.
- **Checks:** unit tests cover the values and the QML output. On 2026-12-15, Qt 6.12's `qml` loaded the singleton and read correct values, and `qmllint` passed.
- **Not yet:** the export runs at install time, so a theme setting (`0500`) will have to re-run it when the theme changes.


Zed theme → a flat token file (colors, radii, spacing, fonts) that non-GPUI parts read: the KWin QML lock screen, the KDE color scheme and KWin decoration (`0003` §2), the QML overview (`0800`), niri's config (focus ring, borders), and the unaccepted QML Alt-Tab (`0400`). Generate it from the same theme zee renders with, so they can't drift. Format: JSON plus a QML singleton generated from it.

## 2. Lock screen, per compositor

**KWin: done (2026-12-15).** Built differently from the plan below, because Plasma 6 moved the lock screen out of the look-and-feel package:
- **Where kscreenlocker looks:** its greeter (`/usr/lib/kscreenlocker_greet`, 6.8.3) loads `contents/lockscreen/LockScreen.qml` from a **Plasma shell package** (`Plasma/Shell`, `X-Plasma-APIVersion` ≥ 2), chosen like plasmashell's own shell: `PLASMA_DEFAULT_SHELL`, or `ShellPackage` in `plasmashellrc` `[Shell]` (both checked on nested KWin with probe packages). A package holding only `lockscreen/` is enough. Breeze's lives in `org.kde.plasma.desktop` (plasma-desktop); no look-and-feel package has one any more.
- **So it's part of the session, not the theme:** `plasma/session/shell/` is the package `io.github.paradigmpost.zee`, installed by `script/install-session` with the tokens exported into `contents/lockscreen/theme/`. `zee-session` sets `PLASMA_DEFAULT_SHELL` to it. KWin inherits that and hands it to the greeter.
  - Setting it globally would also switch plasmashell's shell in normal Plasma: plasmashell falls back to `org.kde.plasma.desktop` for what ours lacks (the structure plugin sets that fallback), but names its saved layout after the shell, so you'd get an empty desktop. So it's only set in zee sessions, and the plasmashell drop-in removes it (`UnsetEnvironment=PLASMA_DEFAULT_SHELL=io.github.paradigmpost.zee`, only our value) in case the user manager keeps it for a later normal login.
  - Normal Plasma keeps Breeze's lock screen.
- **The QML:** `LockScreen.qml` only reads the greeter's globals (`authenticator`, `kscreenlocker_userName`, `wallpaper`) and passes them to `LockScreenUi.qml`. That's needed: inside `LockScreenUi { authenticator: authenticator }` the name resolves to the item's own property. The UI: the greeter's wallpaper, blurred and dimmed; a large clock and the date; a card with the user's name, a password field, and a line for PAM's messages and errors (shakes on a wrong password). The flow follows Breeze's (6.8): `startAuthenticating()` every second while locked, `respond(password)`, `failed(0)` → message and retry, `succeeded()` → `Qt.quit()`, or an Unlock button when PAM succeeded without asking (no password set).
- **Tests:**
  - `tests/ui/lockscreen.sh` runs the real greeter (testing mode) on nested KWin with `PLASMA_DEFAULT_SHELL`, checks our QML loads with no warnings and PAM prompts, and renders every state with stand-ins as an ordinary window (`tests/lockscreen/Preview.qml`).
  - `tests/lockscreen/preview` renders the same states offscreen, fast, but with the software renderer (no wallpaper blur).
  - The real greeter can't be screenshot: KWin hides the screen from capture while it's up. And tests never type a password: `pam_faillock` would count a wrong one against the real account.
- **Not yet:**
  - The greeter's wallpaper is kscreenlocker's own setting (System Settings → Screen Locking → Appearance; `org.kde.image`, default "Next"), not the desktop's. Match zee's wallpaper (§4) with `0500`.
  - ⚠ That Appearance page loads the shell package's `lockscreen/config.qml`, which ours doesn't have. Check what the page does in a zee session.
  - Caps Lock warning, keyboard layout switcher, media controls, switching user, the other authenticators' UI (fingerprint, smartcard): Breeze has them; add as needed.
  - Several monitors: the greeter makes one view per output (two `ready` lines with two nested outputs); check on real hardware with `0700`.

Planned 2026-12-14 (KWin part superseded by the above):

Decided 2026-12-14, after Phase 0 found that KWin 6.8 doesn't offer `ext-session-lock-v1`:
- **KWin:** a **QML lock screen** for KWin's own locker (`kscreenlocker`), shipped as the lock-screen part of a Plasma look-and-feel package (`contents/lockscreen/LockScreen.qml`), the same package as `0003` §2's color scheme and decoration, themed from the token export. KWin keeps the locking, authentication (PAM) and multi-monitor coverage; we only supply the visuals.
- **niri:** GPUI on `ext-session-lock-v1`. Patch it into our GPUI fork and try to get it merged upstream (`0110`). Authentication via PAM is on us here. Now part of `0005` ("Decided", 2026-12-15): built 2026-12-16 as `zee lock-screen` (`crates/shell/src/lock/`) on the fork's `zee-lock-screen` branch; details in `0005` 1.2.
- Keep the two looking alike: same layout, same tokens. The lock screen is a per-compositor plug-in point, like the overview.

## 3. OSDs and media keys — done (2026-12-15), except checks in a real session

Built:
- **OSD** (`crates/shell/src/osd.rs`): a pill at the bottom of the focused output (Overlay layer, 96 px up), an icon with a bar and percentage or a line of text; hides 1.5 s after the last change.
- **Plasma's OSD service:** zee serves `org.kde.osdService` at `/org/kde/osdService` under the bus name `org.kde.plasmashell`, which Plasma's daemons call (plasmashell never runs in a zee session; if the name is taken, zee doesn't serve it). So PowerDevil's brightness keys show zee's OSD without PowerDevil-specific code: `screenBrightnessChanged(i s s i (iiii))` (6.8, per display) and `keyboardBrightnessChanged(i)`, read from PowerDevil's and plasma-workspace's source (`daemon/brightnessosdwidget.cpp`, `powerdevilscreenbrightnessagent.cpp`, `shell/osd.h`). Also the toggles (touchpad, Wi-Fi, Bluetooth, …), keyboard layout, power profile, `showText` and `hide`. Not `volumeChanged`: that's plasma-pa's, which lives in plasmashell.
- **Volume** (`audio.rs`): `zee msg volume-up|volume-down|volume-mute|mic-mute` through `wpctl` (WirePlumber), 5% steps capped at 100%, then the OSD. `script/nested` sets `ZEE_AUDIO_FAKE` (an in-memory device): the nested session would reach the real PipeWire. The tray's sound applet (`0100`) will need live state, which wants a native PipeWire or Pulse client instead.
- **Keys:** `zee-kwin.js` registers zee's four volume actions with no keys; `zee-session-kwin take` moves Plasma's audio applet's keys (kglobalaccel component `kmix`: `increase_volume`, `decrease_volume`, `mute`, `mic_mute`) to them, saving the originals in `~/.local/state/zee/kmix-shortcuts.saved`, and `restore` gives them back. With no `kmix` component (a fresh account), zee takes the standard keys. The small steps (Shift+Volume) and microphone volume stay with the applet: dead in a zee session for now.
- **Test:** `tests/ui/osd.sh` on both compositors: the volume commands, and Plasma's OSD calls over D-Bus as PowerDevil makes them.
- **Not yet:**
  - The key swap can't run nested (no kglobalaccel): check in a real session that the volume keys work and that a normal login has them back on the applet.
  - Media playback keys (play/pause, next; component `mediacontrol`, also inside plasmashell): with MPRIS, `0100`.
  - On niri and `0005`'s logins without PowerDevil, brightness is zee's (`0100`).

Planned 2026-12-14:

- Volume and brightness OSDs: an overlay layer surface, Zed-styled, on the focused output.
- **Volume keys:** in Plasma, plasma-pa inside plasmashell handles them, so a zee session has none until zee does. zee needs a PipeWire/Pulse volume service (shared with the tray's sound applet, `0100`) and KWin shortcuts for the media keys (add them to `plasma/session/zee-kwin.js`; on niri, `binds` calling `zee msg`).
- **Brightness:** PowerDevil still handles the keys in a zee session; show an OSD from its D-Bus signals (`org.kde.Solid.PowerManagement.Actions.BrightnessControl` `brightnessChanged`). On niri, brightness and its keys are ours (see `0100`).

## 4. Desktop background — done (2026-12-15)

`background.rs`: a Background-layer surface per output, under the panel. The image is `$ZEE_WALLPAPER` (a file or a wallpaper package), else Plasma's own setting (the first `org.kde.image` `Image=` in `plasma-org.kde.plasma.desktop-appletsrc`, so a zee login looks like the Plasma one), else the theme's background color. A package resolves to its smallest image covering the output (size × scale), else its largest; the image is cover-fitted. Clicks on it close zee's popovers: a grabbing popup is dismissed by the compositor only on clicks in other clients. Test: `tests/ui/background.sh` (pixel check).

Left for later (with `0500` settings):
- Reload when the setting changes (today: read once at start-up).
- Per-output wallpapers (Plasma keeps one per containment/screen; we use the first), slideshows, fill modes other than cover, `images_dark` variants for dark mode.
- On niri, Plasma's config may not exist: `$ZEE_WALLPAPER` or the color until settings land.

## 5. Power menu — done (2026-12-15)

`crates/shell/src/power.rs`, in the gear menu (`tray/quick_settings.rs`) below Night Light: Lock Screen, Suspend, Log Out…, Restart…, Shut Down…. Also `zee msg lock|suspend|log-out|restart|shut-down` for key bindings (no confirmation: bindings are deliberate).
- **Routes**, chosen from what's running, so it works on every login (`0005`): with ksmserver (`org.kde.Shutdown`, "Plasma (zee)") log out/restart/shut down go through it, so apps are asked to close and the session is saved; without it, logging out quits niri (`niri msg action quit`) or ends the logind session, and restart/shut down go to logind. Lock goes to logind on KWin (`Session.Lock`; kscreenlocker locks on its signal) and to zee's locker on niri; suspend always goes to logind.
- **Asking first:** the three that end the session rebuild the menu in place into "Restart now?" with the action selected (Enter again confirms) and Cancel below.
- **Safety:** `script/nested` sets `ZEE_POWER_DRY_RUN`, which only logs `power: would <action> via <route>`. Nested sessions share the real system bus: without it a click would act on this machine.
- **Test:** `tests/ui/power.sh`: every command and its route on both compositors; the menu's confirm, cancel and confirm again on KWin (keyboard).
- **Not yet:** a real session's Lock and Suspend (check by hand after install); on niri, Lock goes to zee's own locker (`0005` 1.2).

## 6. Settings and polish

- ~~Settings for theme and density.~~ Moved to `0500-settings.md` (2026-12-15): they need its settings store and UI, and nothing in 0001 waits on them.
- Typography: IBM Plex Sans looks poor at large sizes (user feedback, 2026-12-15); try other weights or sizes, or a different large-text face, without changing the system fonts used elsewhere. The only large text so far is the lock screen clock (88 px, Plex Sans Light). Compared 2026-12-15, rendered with Qt: Plex Sans Light, ExtraLight, Thin, Regular and Condensed Light; Plex Mono Light; Lilex Light; Plex Serif Light. Picked 2026-12-15, for the clock only: Lilex Light, Zed's mono face (`Tokens.monoFontFamily`). A clock suits a mono face; most large text won't. Before adding other large text, pick a large-text face with the user (the comparison above is a starting point) rather than reusing Lilex.
- Check with a real niri (TTY): gamma Night Light, keyboard navigation in panel popovers, holding Alt in the switcher (0000 Phase 3).
- ~~`tests/ui/night-light.sh` on KWin depends on the time of day.~~ Fixed 2026-12-15: the test sets the nested kwinrc's `NightColor` `Mode=Constant` ("always on"), so the target is the night temperature at any hour.
- ~~Window-list check mark on niri.~~ Fixed 2026-12-15: with no focused window, the list checks the one the button shows, the most recently focused.
