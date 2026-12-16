# KWin vs niri in zee

zee runs as the desktop shell on three logins ([`plans/0005-standalone-sessions.md`](plans/0005-standalone-sessions.md)):

- **Zee (KWin)** (`kwin/session/`): standalone KWin + zee + minimal KDE helpers (PowerDevil, polkit agent, KDE portal, Night Time). No Plasma session (`startplasma-wayland`, `plasmashell`, `ksmserver`, `kded`).
- **Zee (niri)** (`niri/session/`): standalone niri + zee + PowerDevil + polkit agent + GNOME/GTK portals. No Plasma at all.
- **Plasma (zee)** (`plasma/session/`): Plasma 6's full session with `plasmashell` swapped out for zee. Transitional option while the standalone logins mature.

---

## What Plasma's session provides that neither standalone login has yet

Everything below lives in Plasma's session daemons (`ksmserver`, `kded`, `plasmashell`), so neither **Zee (KWin)** nor **Zee (niri)** runs it:

- **Graceful session restore** (`ksmserver`, `plasma-restoresession`): asking apps to close on logout and restoring open windows on the next login. Not planned for standalone logins.
- **Live GTK/Qt settings sync** (`kde-gtk-config`, Plasma Global Theme): automatically rewriting GTK `gsettings`/`settings.ini`, fonts, and cursor when changed in System Settings. Persisted settings from earlier Plasma logins carry over on an existing account; fresh accounts wait on [`plans/0007-theme-sync.md`](plans/0007-theme-sync.md).
- **Third-party tray watcher & legacy X11 tray** (`kded`'s `statusnotifierwatcher`, `xembedsniproxy`): waits on [`plans/0100-system-tray.md`](plans/0100-system-tray.md) (zee doesn't draw SNI tray icons on any login yet).
- **Clipboard daemon** (`klipper`): waits on [`plans/0100-system-tray.md`](plans/0100-system-tray.md) §2.2.
- **Wi-Fi secret agent & Bluetooth agent** (`kded` / `plasma-nm` / BlueDevil): wait on [`plans/0200-extra-tray-applets.md`](plans/0200-extra-tray-applets.md).

---

## Zee (KWin) vs Zee (niri)

| Area | Zee (KWin) | Zee (niri) |
|---|---|---|
| **Window model** | Traditional floating, quick-tiling, maximize, minimize, virtual desktops | Scrollable tiling (no minimize), per-monitor workspaces, built-in overview |
| **Title bars & frames** | KWin draws Zed-styled Aurorae title bars and hides them when fully maximized ([`plans/0003-title-bars.md`](plans/0003-title-bars.md)) | No server-side title bars; drop shadows (`niri.kdl`), client-side bars drawn by the app |
| **Global shortcuts** | KWin's built-in `kglobalaccel` (shared config with Plasma, so `zee-session-kwin take`/`restore` borrows Alt+Tab and volume keys for the session) | `niri.kdl` `binds` calling `zee msg …`; isolated from Plasma (`~/.config/zee/niri.kdl`) |
| **Lock screen** | Built-in `kscreenlocker` with zee's QML theme via `PLASMA_DEFAULT_SHELL` ([`plans/0001-lock-osd-polish.md`](plans/0001-lock-osd-polish.md) §2): real wallpaper blur, native `Meta+L`/`Ctrl+Alt+L`, lid-close actions lock cleanly | `zee lock-screen` in GPUI on `ext-session-lock-v1`: dimmed wallpaper (no blur), PAM service `/etc/pam.d/zee-lock`, `Super+Alt+L`. Known gap: lid set to "turn off screen" or "do nothing" doesn't lock (niri owns `org.freedesktop.ScreenSaver` without `Lock`; default lid=suspend still locks via logind) |
| **Idle & DPMS (screens off)** | KWin handles idle lock (`kscreenlocker`) and DPMS (`org_kde_kwin_dpms`), so PowerDevil turns screens off natively | zee's `idle.rs` runs on `ext-idle-notify-v1` (paused by niri's `org.freedesktop.ScreenSaver.Inhibit`): idle lock from `kscreenlockerrc`, idle screen-off from `powerdevilrc` via `niri msg action power-off-monitors` |
| **Brightness keys** | PowerDevil handles brightness keys directly through KWin's `kglobalaccel`; OSD returns through zee's `org.kde.osdService` | `niri.kdl` binds call `zee msg brightness-up/down` (`brightness.rs`) → PowerDevil's `org.kde.ScreenBrightness` D-Bus API; OSD returns through zee's `org.kde.osdService` |
| **Night Light** | KWin's built-in color-pipeline Night Light (`org.kde.KWin.NightLight`) + standalone `knighttimed` schedule; works with ICC profiles and HDR | zee's `wlr-gamma-control` ramp (`backend-niri`); manual toggle, no schedule yet |
| **Portals & screen sharing** | `xdg-desktop-portal-kde` (D-Bus activated under `XDG_CURRENT_DESKTOP=KDE`) | `xdg-desktop-portal-gnome` + `-gtk`, pinned for Zee (niri) via `zee-portals.conf` (`XDG_CURRENT_DESKTOP=zee:niri`) so a user's KDE `portals.conf` doesn't hijack niri |
| **Display configuration** | KWin manages output layout, fractional scaling, and HDR; configurable in System Settings (`kcm_kscreen`) | Configured in `~/.config/zee/niri.kdl` (or `wlr-output-management` tools like `wdisplays`) |
| **X11 apps (XWayland)** | Built-in (`kwin_wayland_wrapper --xwayland`) | On-demand via `xwayland-satellite` |
| **Session shutdown / logout** | `zee msg log-out` stops `zee-kwin.service` via systemd, letting `zee-kwin-shell.service` restore KWin shortcuts before KWin exits | `zee msg log-out` runs `niri msg action quit --skip-confirmation` |
| **Compositor effects** | KWin effects & blur (Overview/Window View unloaded during zee sessions until [`plans/0800-overview-animations.md`](plans/0800-overview-animations.md)) | niri's built-in overview (`Mod+O`) and animations |

---

## Shared across both standalone logins

Both **Zee (KWin)** and **Zee (niri)** run the same GPUI shell and core helpers:

- Top panel, workspace switcher, window list, app launcher, Alt-Tab switcher, notifications daemon (`org.freedesktop.Notifications`), volume keys + OSDs (`org.kde.osdService`), desktop wallpaper, and power menu.
- Standalone `PowerDevil` (idle dimming/suspend, battery warnings, backlight/DDC brightness) and standalone `polkit-kde-agent`.
- Toolkit themes (`themes/`): GTK 3/4 stylesheets, Zee icon theme, and KDE color scheme (plus Aurorae decoration on KWin), loaded via `XDG_CONFIG_DIRS=~/.config/kdedefaults:…` and `QT_QPA_PLATFORMTHEME=kde`.
