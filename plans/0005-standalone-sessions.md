# 0005 — Sessions without Plasma: "Zee (niri)" and "Zee (KWin)"

Status: **Zee (niri) and Zee (KWin) built (2026-12-16); real-login checks and Order 3 next.** See "Order" and "Where niri stands". Reopens `0000` §7's "How much of Plasma to keep: all of it except plasmashell".
Follows: [`0000-gpui-shell.md`](0000-gpui-shell.md). Sets the rules for [`0100-system-tray.md`](0100-system-tray.md) and [`0300-notifications.md`](0300-notifications.md), which come later by number but are partly built already (see "What this means for 0100 and 0300").

## Goal

Words: a **session** (or "login" below, as in "the Zee (niri) login") is what runs after you log in: compositor, zee and helpers, listed in `/usr/share/wayland-sessions/`. The **login screen** is the display manager (SDDM here), shared by every session; its look is [`0150-sddm-theme.md`](0150-sddm-theme.md).

zee becomes the desktop, not a skin for Plasma. Two logins, both named for what runs under zee:

- **Zee (niri):** niri plus zee. No Plasma at all.
- **Zee (KWin):** KWin plus zee, without Plasma's session: no `startplasma-wayland`, no plasmashell, no ksmserver, no kded running Plasma's modules.

"Plasma (zee)" (today's login, `plasma/session/`) stays while these grow. It either goes away or stays as the easy option for people who want Plasma underneath; decide when Zee (KWin) works.

What "without Plasma" means, precisely: zee doesn't **run** Plasma's session. KDE libraries and standalone KDE programs are fine as dependencies:
- KWin itself links Plasma libraries (`libplasma`, `plasma-activities`) and kscreenlocker (checked: Arch `kwin` 6.8.3).
- The KDE portal and PowerDevil need the `plasma-workspace` package installed (checked: Arch's dependencies), but not Plasma's session running.

## Decided (2026-12-15)

- **Lock screen on niri: GPUI**, on `ext-session-lock-v1`, looking like the KWin one (`0001` §2). Its own process (`zee-lock`), so a crash in the shell can't strand a locked screen.
  - GPUI work happens on the fork's `zee-lock-screen` branch (`paradigmpost/gpui`), which Claude may push to freely; it merges into `zee-trunk` when it works. Upstreaming is `0110`.
  - Passwords go through PAM with zee's own service file, `/etc/pam.d/zee-lock` (`auth include login`, like swaylock's), installed with `sudo` by the niri installer. Tests use a stand-in authenticator and never touch real PAM (`pam_faillock`).
- **Power and brightness: PowerDevil on every login**, run standalone (`/usr/lib/org_kde_powerdevil`, its own systemd user unit). Well maintained, and writing our own is out of zee's scope; it can be replaced later. What it does and doesn't do on niri (checked 2026-12-15 in its 6.8.4 binaries):
  - Works anywhere: idle detection (KIdleTime's Wayland plugin speaks `ext_idle_notifier_v1`, which niri and KWin have), dimming and brightness (backlight helper, DDC), suspend, lid and power buttons (logind), low-battery notifications (to zee), and its OSDs (to zee's `org.kde.osdService`, `0001` §3).
  - Turning screens off uses libkscreen's `org_kde_kwin_dpms`, which niri lacks: on niri zee turns them off (`niri msg action power-off-monitors`) when PowerDevil asks or on its own idle timer. ⚠ Pick which once PowerDevil runs.
  - Locking: PowerDevil calls `org.freedesktop.ScreenSaver.Lock`. KWin serves that interface; on niri zee serves it and starts `zee-lock`. Apps also call its `Inhibit` (videos); zee passes those to PowerDevil (`org.kde.Solid.PowerManagement.PolicyAgent.AddInhibition`). ⚠ Superseded on niri (2026-12-16): niri serves that interface itself, without `Lock`; see 1.2.
  - Brightness keys: PowerDevil registers them with kglobalaccel, which lives in KWin. On niri, niri `binds` call zee commands that call PowerDevil's `org.kde.ScreenBrightness` D-Bus API; the OSD comes back through zee's OSD service.
  - Lock before sleep: KWin's locker does it on Plasma; on niri zee does (logind `PrepareForSleep`, with a delay inhibitor until the lock is up).
  - ⚠ Check on a real niri login (not nested: it would dim and suspend this machine) that it runs without Plasma's session.
- **Idle and brightness move here from `0100`** (§2.4, §3): they're session pieces, needed before tray applets. `0100` keeps the brightness slider UI.
- **Theme sync** (GTK and Qt settings without kde-gtk-config and the Global Theme) is [`0007-theme-sync.md`](0007-theme-sync.md).
- System files needing root (the session's `.desktop` in `/usr/share/wayland-sessions/`, `/etc/pam.d/zee-lock`): the installer prints the `sudo` commands, as `script/install-session` does.

## Can't niri reuse the Plasma login or its lock screen?

No (checked 2026-12-15):
- **The login:** "Plasma (zee)" is `startplasma-wayland`, which always starts KWin, and Plasma's services lean on KWin for global shortcuts (kglobalaccel is inside KWin), locking, output configuration and the window list. A niri login is its own small session, reusing the parts of Plasma that run standalone (PowerDevil, the polkit agent).
- **The lock screen:** kscreenlocker isn't a standalone locker. KWin does the locking itself (input, hiding the screen) and runs the greeter as its UI over a private channel; niri locks through `ext-session-lock-v1`, which the greeter doesn't speak. Reusing our QML would take a small Qt host program speaking `ext-session-lock-v1`, plus our own PAM: about as much work as GPUI, in C++. GPUI it is.

## What niri users typically run

For comparison, not as dependencies:
- **Lock:** `swaylock` (niri's default config binds Super+Alt+L to it; checked in niri 26.04's built-in config); also `hyprlock`, `gtklock`, or the lock built into a full shell (DankMaterialShell, Noctalia). With `swayidle`/`hypridle` for idle → lock → screens off → suspend.
- **Login screen:** any display manager; it isn't per-session. niri ships a session entry (`niri.desktop`, running `niri-session`, its systemd integration). Common: greetd with `tuigreet` or `regreet`, SDDM, GDM. This machine runs SDDM, which lists every installed session. zee gets its own SDDM theme (decided 2026-12-15, [`0150-sddm-theme.md`](0150-sddm-theme.md)).

### swaylock and swayidle next to PowerDevil

- **swaylock** doesn't conflict with PowerDevil: it's only a locker, an alternative to `zee-lock`. It does conflict with `zee-lock` itself: only one client can hold `ext-session-lock-v1`. Usable as a stand-in while `zee-lock` is built: zee's `org.freedesktop.ScreenSaver.Lock` runs `swaylock` until then.
- **swayidle** overlaps PowerDevil: both are idle policies (timeouts → dim, screens off, suspend), so running both for the same actions means two timers and two sets of inhibitions. Both honor Wayland idle inhibitors (`ext-idle-notify-v1` respects them), but only PowerDevil sees D-Bus inhibitions (`org.freedesktop.ScreenSaver.Inhibit`, `PowerManagement.Inhibit`), so swayidle could turn screens off during a video PowerDevil knows about. It could fill only PowerDevil's gaps (screens off, `before-sleep` lock), but then it still misses those inhibitions. Not used: zee fills the gaps and sees the same inhibitions PowerDevil does.

## Order

1. **Zee (niri)** first, in this order:
   1. **The session** — built 2026-12-15; real login checked 2026-12-16 (works). (What the login screen starts once you've logged in; not the login screen itself, which is SDDM's, `0150`): `niri/session/` with its own installer, next to `plasma/session/`: a session entry in `/usr/share/wayland-sessions/`, a systemd user target starting zee and the standalone helpers (polkit agent, portals, PowerDevil, Night Light), and niri `binds` for zee's commands (launcher, switcher, volume, brightness).
   2. **Lock, idle and sleep:** `zee-lock` (GPUI fork branch above), lock before sleep, idle lock, idle screens off. Built 2026-12-16 and used on a real login (lock, suspend, unlock).
   3. **Brightness and its keys** through PowerDevil (`brightness.rs`, `niri.kdl.in`). Built 2026-12-16.
   *(Theme sync (`0007`) follows once Zee (KWin) is up; SDDM theme is `0150`; the SNI tray watcher stays in `0100`.)*
   Built for 1.1 (`niri/session/`, `script/install-niri-session`):
   - `zee-niri-session` (what SDDM runs) is the systemd part of niri's `niri-session`, starting `zee-niri.service` instead of `niri.service`: niri with `--config ~/.config/zee/niri.kdl`, which pulls in `zee-niri-shell.service` (zee) and `zee-niri-polkit.service` (KDE's agent; Plasma's unit isn't ordered after niri). Nothing is enabled: only `zee-niri.service` starts them, so other sessions never do. The plain "Niri" login and `~/.config/niri/config.kdl` are untouched.
   - niri config: zee's defaults (`niri.kdl.in`, derived from niri's default config: no waybar; launcher, switcher, volume and lock keys call `zee msg`; Mod+T through `xdg-terminal-exec`; drop shadows instead of the focus ring; zee's wallpaper as the overview backdrop) are installed to `~/.local/share/zee/niri.kdl` and replaced on every install. `~/.config/zee/niri.kdl` is the user's, created once: it includes the defaults and adds or overrides.
   - Portals: `niri/session/zee-portals.conf` (GNOME, GTK — matching `niri-portals.conf`) installed to `~/.config/xdg-desktop-portal/zee-portals.conf`, selected via `XDG_CURRENT_DESKTOP=zee:niri` (`zee-niri.desktop.in` + `zee-niri.service` `ExecStartPost` + `niri.kdl.in` `environment {}`), so a user's KDE `portals.conf` doesn't hijack niri while KDE sessions stay untouched. Night Light is zee's (gamma, `backend-niri`), so no helper for it.
   - Brightness keys (1.3): `XF86MonBrightnessUp/Down` (and `Shift+` for 1% small steps) call `zee msg brightness-up|down|up-small|down-small` → PowerDevil `org.kde.ScreenBrightness.AdjustBrightnessStep`; PowerDevil sends the OSD back through zee's `org.kde.osdService`.
   - Test: `tests/ui/niri-session.sh` validates the config and runs what each binding spawns. Nested niri doesn't apply bindings to the test's virtual keyboard, so the keys themselves are part of the real-login check.
   - Real-login check: the session starts from SDDM, the panel comes up, Mod+D/Mod+Space, Alt+Tab (hold and release), the volume keys with the OSD, the polkit prompt (e.g. `pkexec true`), screen sharing in a browser, log out (power menu, and Mod+Shift+E), and that the plain "Niri" login still works.
   Built for 1.2:
   - GPUI: `WindowKind::SessionLock` on the fork's `zee-lock-screen` branch (`ext-session-lock-v1`: the first lock window locks, later ones join the lock, one per display; `Window::session_lock_state`, `Window::unlock_session`). Merged into the fork's `zee-trunk` 2026-12-16.
   - The locker is `zee lock-screen` (`crates/shell/src/lock/`), a second process of the same binary rather than a separate `zee-lock` executable: it shares the theme, the text field and the wallpaper lookup, and still can't take the shell down with it. It looks like the KWin one (wallpaper dimmed rather than blurred: GPUI has no blur), one window per display, each with its own field.
   - PAM: service `zee-lock` (`niri/session/zee-lock.pam`: `auth` and `account include login`), on its own thread, conversing like kscreenlocker: PAM's prompts and messages show, extra prompts (a one-time code) are answered in the field, and an account without a password gets an Unlock button. Without `/etc/pam.d/zee-lock` it uses `login`'s rules (PAM's `other` would deny everyone). Tests use `ZEE_LOCK_TEST_PASSWORD`, honored by debug builds only. Nested sessions never reach PAM: `script/nested` sets `ZEE_LOCK_NO_PAM` (without a test password nothing unlocks), the driver fails a scenario that leaves a locker running and kills it, and `lock.sh` types only after the locker logs its stand-in. (Before those, 2026-12-16, a test run typed into a real-PAM locker and three failures landed in this machine's `pam_faillock`.) `zee lock-screen --preview` shows the screen in a window, never with PAM, since niri doesn't capture a locked screen.
   - The shell (`screensaver.rs`, niri only): starts the locker for `zee msg lock` (keys, the power menu), when idle, for logind's `Lock` and on `PrepareForSleep` (holding a delay inhibitor until locked, at most 3 s; skipped if "lock after waking from sleep" is off); restarts it if it dies while locked (5 times a minute at most); sets logind's `LockedHint`. logind's `Unlock` (`loginctl unlock-session`, which takes an admin) unlocks, as on Plasma: a way back in from another TTY.
   - Idle lock and screens off (`idle.rs`): both run on `ext-idle-notify-v1` (paused by niri's `org.freedesktop.ScreenSaver` inhibitors):
     - idle lock follows kscreenlocker's settings (`kscreenlockerrc`: `Autolock`, `Timeout`, `LockOnResume`);
     - screens off follows PowerDevil's DPMS settings (`powerdevilrc` `[AC][Display]` / `[Battery][Display]`: `TurnOffDisplayWhenIdle`, `TurnOffDisplayIdleTimeoutSec`, `TurnOffDisplayIdleTimeoutWhenLockedSec`, defaults 600 s AC / 300 s battery / 60 s when locked) and calls `niri msg action power-off-monitors`, since PowerDevil's DPMS needs KWin's `org_kde_kwin_dpms`.
   - `org.freedesktop.ScreenSaver` is niri's (found 2026-12-16 on a real login): `niri --session` serves it with only `Inhibit`/`UnInhibit`, which pause its idle notifications (PowerDevil's idle time and zee's idle lock/DPMS), and keeps the name. So zee doesn't serve it, and PowerDevil's own `Lock` calls fail: a lid set to "turn off screen" or "do nothing" doesn't lock. The default, suspend, locks through logind.
   - PowerDevil: `zee-niri-powerdevil.service`, a copy of Plasma's unit ordered after niri.
   - Test: `tests/ui/lock.sh` (locking, a wrong and a right password, a killed locker) and `tests/ui/idle-lock.sh` (idle lock + idle screen-off dry run).
   - Real-login check: lock from the gear menu, Super+Alt+L and `loginctl lock-session`; a wrong password, then the right one; suspend (the screen is locked on resume); PowerDevil's idle dimming, idle lock, idle screen-off (moving the pointer wakes the lock screen without crashing); brightness keys + OSD; a video in a browser keeps the screen on; `journalctl --user -u zee-niri-powerdevil` is free of errors about a missing Plasma.
   Where niri stands (2026-12-16, after real logins):
   - Works: login, panel, launcher, switcher, volume keys, polkit, lock (keys, menu, logind, before sleep, idle), wallpaper (transparent workspaces), PowerDevil running, dark mode (verified on real login), drop shadows replacing the focus ring, `zee-portals.conf`, idle screen-off (`idle.rs` + `niri msg action power-off-monitors`), brightness keys (`brightness.rs`).
   - Real-login fixes that day: the installed binary predated the GPUI lock-surface fix (red screen); crashing lockers counted PAM failures (PAM now starts only after Enter); `/etc/pam.d/zee-lock` lacked `account`; niri owns `org.freedesktop.ScreenSaver` (zee no longer serves it); `zee lock-screen` lacked `QuitMode::Explicit` so monitor disconnect/sleep closed the last window and exited while locked (red screen), and `spawn_locker` hit Linux's ` (deleted)` `/proc/self/exe` suffix after reinstalling without restarting `zee-niri-shell`.
   - Needs a check on a real login after reinstalling (`script/install-niri-session`): monitor sleep/wake while locked, idle screen-off, brightness keys + OSD, `zee-portals.conf`, video keeping screen awake. (`script/ui-test niri lock idle-lock niri-session` all passed 2026-12-16.)
   - Left before moving on to Zee (KWin): only the checks above (all niri code is built). Known gap: a lid set to "turn off screen"/"do nothing" doesn't lock.
   - Moved to later plans (not blocking Zee (niri)): rest of `0007` (GTK/Qt/cursor writer, after Zee (KWin)), SDDM theme (`0150`), SNI tray watcher (`0100`), Wi-Fi secret agent (`0200`), packaging (`0250`). Keyboard layout stays out of scope (`0200`).
2. **Zee (KWin)** — **built 2026-12-16** (`kwin/session/`, `script/install-kwin-session`):
   - `zee-kwin-session` (what SDDM runs) mirrors `zee-niri-session`: exports `XDG_SESSION_TYPE=wayland`, `XDG_CURRENT_DESKTOP=KDE` (so `xdg-desktop-portal-kde` runs and Zee (niri)'s `zee-portals.conf` never matches), `XDG_CONFIG_DIRS=~/.config/kdedefaults:…` + `QT_QPA_PLATFORMTHEME=kde` (`0007`), and `PLASMA_DEFAULT_SHELL=io.github.paradigmpost.zee` (for `kscreenlocker`, `0001` §2); starts `zee-kwin.service`; on exit stops `graphical-session.target` via `zee-kwin-shutdown.target` and unsets all session env vars so normal Plasma never inherits `PLASMA_DEFAULT_SHELL`.
   - `zee-kwin.service` runs `/usr/bin/kwin_wayland_wrapper --xwayland` (`Type=dbus`, `BusName=org.kde.KWinWrapper`, which exports `WAYLAND_DISPLAY`/`DISPLAY`/`XAUTHORITY` to systemd and D-Bus before registering the name) and pulls in `zee-kwin-shell.service`, `zee-kwin-polkit.service`, `zee-kwin-powerdevil.service` and `zee-kwin-knighttimed.service` (`ConditionPathExists=/usr/lib/knighttimed`). Nothing is enabled; normal Plasma and "Plasma (zee)" are untouched.
   - `zee-kwin-shell.service` sets `Environment=ZEE_SESSION_UNIT=zee-kwin.service` so `zee msg log-out` / power menu → Log Out stops `zee-kwin.service` (`power.rs`, `Route::Systemd`). Because systemd shuts down in reverse `After=` order, `zee-kwin-shell.service` stops first and runs `ExecStopPost=zee-session-kwin restore` while KWin is still alive, returning Alt+Tab, volume keys, effects and window borders cleanly before KWin exits.
   - `xdg-desktop-portal-kde` stays D-Bus activated (`plasma-xdg-desktop-portal-kde.service`, `PartOf=graphical-session.target`), so no duplicate unit is needed.
   - Locking stays `kscreenlocker` inside KWin (`Meta+L`/`Ctrl+Alt+L` live in `libKScreenLocker`, no `ksmserver` needed); `screensaver.rs`/`idle.rs` stay niri-only.
   - Real-login check: install (`script/install-kwin-session` + printed `sudo install` for `/usr/share/wayland-sessions/zee-kwin.desktop`), log in from SDDM, verify no `plasmashell`/`ksmserver`/`kded6` running; panel, launcher (`Meta+Space`), Alt+Tab, volume keys + OSD, brightness keys + OSD, maximized title bars hidden (`0003`), lock screen (`Meta+L` + gear menu → Lock Screen, zee QML theme), polkit prompt (`pkexec true`), Night Light toggle, dark mode in KDE/Qt/GTK apps, browser screen sharing (KDE portal), Log Out (returns to SDDM and restores shortcuts cleanly in normal Plasma).
3. Decide the fate of "Plasma (zee)", and rename the logins: today's `Name=` only, keeping `zee-plasma.desktop` so display managers remember the last session.

## Each Plasma piece

From the systemd user units a Plasma 6 login starts (`/usr/lib/systemd/user/plasma-*.service`), plus the parts that aren't units. "Ours" means zee or a zee-owned helper; "standalone" means a KDE program run without Plasma's session.

| Piece (unit) | Today ("Plasma (zee)") | niri | KWin without Plasma |
|---|---|---|---|
| Session start, logout, session restore (`ksmserver`, `plasma-restoresession`, startplasma) | Plasma; zee's power menu logs out through ksmserver (`0001` §5) | Ours (systemd user target); logout and shutdown already fall back to niri/logind when ksmserver isn't there (`power.rs`, 2026-12-15); no session restore | Same as niri, starting KWin instead |
| Shell (`plasmashell`) | **zee** | zee | zee |
| Login splash (`ksplash`) | Plasma; zee ends it (`splash.rs`) | none | none |
| Compositor, global shortcuts | KWin (kglobalaccel is inside it) | niri (its own key bindings) | KWin |
| Lock screen | kscreenlocker, inside KWin; zee's QML theme (`0001` §2) | Ours: `zee-lock`, GPUI on `ext-session-lock-v1` ("Decided") | **kscreenlocker stays**: KWin 6.8 has no `ext-session-lock-v1` (checked: not in `libkwin`); locking is built in. zee's QML lock screen (`0001` §2). **Checked 2026-12-15:** the greeter loads it from a Plasma *shell* package named by `PLASMA_DEFAULT_SHELL`, which KWin passes on; the package structure comes from libplasma (a KWin dependency), not plasma-workspace, so it needs no Plasma session. |
| Notifications server | **zee** (`0300`) | zee | zee |
| Volume, and its keys (plasma-pa, inside plasmashell) | **zee** (`wpctl`, `0001` §3); the keys borrowed from plasma-pa's `kmix` shortcuts | zee; niri `binds` calling `zee msg volume-up` etc. | zee; with no `kmix` component, zee's KWin script takes the standard keys |
| Tray-icon watcher (SNI, kded's `statusnotifierwatcher`) | Plasma (kded) | Ours (`0100`) | Ours, same code |
| X11 tray icons (`xembedsniproxy`) | Plasma | Drop, or run it standalone | Same |
| Power: idle → dim/suspend, lid, power buttons, battery actions (`powerdevil`) | Plasma | **PowerDevil standalone** ("Decided"); zee adds screens off, `org.freedesktop.ScreenSaver` and lock before sleep | PowerDevil standalone; KWin covers screens off and locking |
| Brightness, and its keys | PowerDevil; its OSD calls reach zee through Plasma's OSD service, which zee serves (`0001` §3) | PowerDevil; niri `binds` → zee commands → its D-Bus API | PowerDevil, keys through kglobalaccel as on Plasma |
| Night Light schedule (`knighttimed`) | Plasma | Ours (`0100`, gamma control) | KWin's Night Light over D-Bus (`0100`); `knighttime` is standalone (checked), so keep it |
| Polkit agent (`polkit-agent`) | Plasma | `polkit-kde-agent` standalone (checked: no Plasma dependency), later ours in GPUI (`0100` §2.6, LUKS) | Same |
| Portals (`xdg-desktop-portal-kde`) | Plasma | niri's usual set (`xdg-desktop-portal-gnome` for screen casting, `-gtk` for the rest) | **Keep the KDE portal standalone**: screen sharing on KWin goes through it |
| Wi-Fi passwords (NetworkManager secret agent, in kded / plasma-nm) | Plasma | Ours (`0200`) | Ours |
| GTK settings sync (kded's `kde-gtk-config`) | Plasma: carries icon theme, fonts and button layout to GTK; colors and window buttons come from zee's GTK stylesheets (`themes/`, `0003` §2), which need no Plasma | Ours: `0007` | Ours, `0007` (running kded standalone would also work: checked, `kded` and `kde-gtk-config` have no Plasma dependency) |
| App launcher (`krunner`) | zee's launcher; KRunner still installed | zee | zee |
| Display layout | KWin (stores it itself in Plasma 6); System Settings to change it | niri's config; `0100` §2.7 | KWin; ⚠ a way to change it without System Settings (`0500`) |
| Keyboard layout, accessibility (`kaccess`), activities (`kactivitymanagerd`), system stats, global menu, startup sound, KRunner's file search | Plasma | Drop unless something needs them | Same; `plasma-activities` stays a library for KWin |
| Settings UI | System Settings | zee's settings (`0500`) | zee's settings; System Settings (standalone, checked) for what zee doesn't cover yet |
| Picking the look | System Settings → Global Theme (`themes/`) | The toolkit themes plus `0007`'s sync; later zee's theme setting (`0500`) | Same as niri (`0007`); the Aurorae decoration and color scheme still apply, since KWin and Qt apps read them without Plasma |

## What this means for 0100 and 0300

They're numbered after this plan but were written first, assuming Plasma stays under KWin (`0000` §7). From now on:

- **`0100`:** build each tray piece so it works with no Plasma underneath; on "Plasma (zee)" it may defer to Plasma's version (and must, where two can't run at once: Klipper vs clipboard history, PowerDevil vs our brightness). `0100` §4's "Session decision" bullet is answered by the table above. The SNI watcher is needed on both new logins, so it's no longer "niri only".
- **`0300`:** zee is the notifications server on every login. The "only when it replaces plasmashell" condition only matters for "Plasma (zee)". Notifications from Plasma's own services (PowerDevil, kded) go away with them on the new logins; their replacements send through zee.
- **`0003` §2:** the theme package keeps working without Plasma except for two things: the Global Theme package (a Plasma feature) and kde-gtk-config's sync. `0007` replaces both on the new logins.
- **`0001`:** the niri lock screen is already planned as GPUI; the KWin one stays a QML theme, as decided there.

## Done when

- **Zee (niri):** a real login with zee, no Plasma processes running; notifications, lock, idle/screens-off/suspend, brightness keys, polkit prompts, screen sharing and portals all work.
- **Zee (KWin):** the same on KWin, with only KWin's own dependencies from KDE running (kscreenlocker inside KWin, the KDE portal, and PowerDevil).
- "Plasma (zee)" kept or retired, logins renamed. *(Full GTK/Qt theme sync follows in `0007`; tray icons follow in `0100`; packaging in `0250`.)*
