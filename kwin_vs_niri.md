# Plasma (zee) vs Zee (KWin) vs Zee (niri)

zee supports three Wayland logins ([`plans/0005-standalone-sessions.md`](plans/0005-standalone-sessions.md)):

- **Plasma (zee)** (`plasma/session/`): full Plasma 6 session (`startplasma-wayland`, `ksmserver`, `kded6`) with `plasmashell` swapped out for zee.
- **Zee (KWin)** (`kwin/session/`): standalone KWin + zee + minimal KDE helpers (PowerDevil, polkit agent, KDE portal, Night Time). No Plasma session.
- **Zee (niri)** (`niri/session/`): standalone niri + zee + PowerDevil + polkit agent + GNOME/GTK portals. No Plasma at all.

---

## Side-by-side comparison

| Area | Plasma (zee) | Zee (KWin) | Zee (niri) |
|---|---|---|---|
| **Session stack** | `startplasma-wayland`, `ksmserver`, `kded6`, Plasma targets (`plasmashell` disabled) | `zee-kwin-session` + `kwin_wayland_wrapper --xwayland` + standalone helpers (no Plasma session) | `zee-niri-session` + `niri --session` + standalone helpers (no Plasma at all) |
| **Window model** | Floating, quick-tiling, maximize, minimize, virtual desktops (KWin) | Same as Plasma (zee) (KWin) | Scrollable tiling (no minimize), per-monitor workspaces, built-in overview |
| **Title bars & frames** | KWin draws Zed-styled Aurorae bars; hidden when fully maximized ([`0003`](plans/0003-title-bars.md)) | Same as Plasma (zee) | No server-side bars; drop shadows (`niri.kdl`), client-side bars drawn by the app |
| **Global shortcuts** | KWin's built-in `kglobalaccel`; `zee-session-kwin take`/`restore` borrows Alt+Tab & volume keys for the session | Same as Plasma (zee) | `niri.kdl` `binds` calling `zee msg …`; isolated in `~/.config/zee/niri.kdl` |
| **Lock screen** | Built-in `kscreenlocker` + zee's QML theme (`PLASMA_DEFAULT_SHELL`, [`0001`](plans/0001-lock-osd-polish.md) §2): blurred wallpaper, `Meta+L`/`Ctrl+Alt+L`, lid-close actions lock cleanly | Same as Plasma (zee) | `zee lock-screen` in GPUI (`ext-session-lock-v1`): dimmed wallpaper (no blur), `/etc/pam.d/zee-lock`, `Super+Alt+L`. Gap: lid set to "turn off screen"/"do nothing" won't lock (default lid=suspend still locks via logind) |
| **Idle & DPMS (screens off)** | KWin handles idle lock (`kscreenlocker`) and DPMS (`org_kde_kwin_dpms`); PowerDevil turns screens off natively | Same as Plasma (zee) | zee's `idle.rs` on `ext-idle-notify-v1` (paused by niri's `org.freedesktop.ScreenSaver.Inhibit`): idle lock (`kscreenlockerrc`) + idle screen-off (`powerdevilrc` → `niri msg action power-off-monitors`) |
| **Brightness keys** | PowerDevil handles keys directly via KWin's `kglobalaccel`; OSD returns through zee's `org.kde.osdService` | Same as Plasma (zee) | `niri.kdl` binds → `zee msg brightness-up/down` (`brightness.rs`) → PowerDevil `org.kde.ScreenBrightness`; OSD returns through zee's `org.kde.osdService` |
| **Media keys (Play/Pause/Next)** | `kded6` (`mprisservice.so`) via `kglobalaccel` | None yet — waits on MPRIS ([`0200`](plans/0200-extra-tray-applets.md)) | `niri.kdl` binds via `playerctl` (optional); native MPRIS waits on [`0200`](plans/0200-extra-tray-applets.md) |
| **Night Light** | KWin's built-in color-pipeline Night Light (`org.kde.KWin.NightLight`) + `knighttimed` schedule; works with ICC profiles & HDR | Same as Plasma (zee) (`zee-kwin-knighttimed.service`, optional) | zee's `wlr-gamma-control` ramp (`backend-niri`); manual toggle, no schedule yet |
| **Portals & screen sharing** | `xdg-desktop-portal-kde` (`XDG_CURRENT_DESKTOP=KDE`) | Same as Plasma (zee) | `xdg-desktop-portal-gnome` + `-gtk`, pinned via `zee-portals.conf` (`XDG_CURRENT_DESKTOP=zee:niri`) so a user's KDE `portals.conf` doesn't hijack niri |
| **Display configuration** | KWin manages layout, fractional scaling, HDR; configurable in System Settings (`kcm_kscreen`) | Same as Plasma (zee) | Configured in `~/.config/zee/niri.kdl` (or `wlr-output-management` tools like `wdisplays`) |
| **X11 apps (XWayland)** | Built into KWin (`--xwayland`) | Same as Plasma (zee) | On-demand via `xwayland-satellite` |
| **Logout & session restore** | `ksmserver` asks apps to close gracefully, restores windows on next login, and `kded6` provides `Ctrl+Alt+Del` session shortcuts | `zee msg log-out` stops `zee-kwin.service` (restoring KWin shortcuts before KWin exits); no session restore | `zee msg log-out` runs `niri msg action quit --skip-confirmation` (`Mod+Shift+E` / `Ctrl+Alt+Del`); no session restore |
| **Theme & GTK/Qt sync** | Plasma Global Theme + `kded6`'s `kde-gtk-config` keep GTK/Qt/cursor synced live | `XDG_CONFIG_DIRS` (`kdedefaults`) + `QT_QPA_PLATFORMTHEME=kde` + toolkit themes; fresh-account GTK/Qt/cursor writer waits on [`0007`](plans/0007-theme-sync.md) | Same as Zee (KWin) |
| **Tray watcher & X11 tray** | `kded6` (`statusnotifierwatcher`) + `xembedsniproxy` run *(zee doesn't render SNI icons yet — [`0100`](plans/0100-system-tray.md))* | None yet — waits on [`0100`](plans/0100-system-tray.md) | None yet — waits on [`0100`](plans/0100-system-tray.md) |
| **Removable drives & automount** | `kded6` (`device_automounter`, `devicenotifications`, `soliduiserver`) handles hotplug notices, automount & LUKS prompts | None yet — waits on Disks & devices ([`0100`](plans/0100-system-tray.md) §2.6) | None yet — waits on Disks & devices ([`0100`](plans/0100-system-tray.md) §2.6) |
| **Wi-Fi & Bluetooth agents** | `kded6` (`networkmanagement.so` Wi-Fi secret agent) + BlueDevil agent | None yet — wait on [`0200`](plans/0200-extra-tray-applets.md) | None yet — wait on [`0200`](plans/0200-extra-tray-applets.md) |
| **Background Plasma services** | `kded6` low-disk / OOM notifications, auto timezone (`ktimezoned`/`geotimezoned`), `baloo` file search, `kaccess`, global menu (`appmenu`/`gmenudbusmenuproxy`), startup sound | Dropped unless needed | Dropped unless needed |
| **Compositor effects** | KWin effects & blur (Overview/Window View unloaded while zee runs until [`0800`](plans/0800-overview-animations.md)) | Same as Plasma (zee) | niri's built-in overview (`Mod+O`) and animations |

---

## Shared across all three logins

- **GPUI shell (`zee`):** top panel, workspace switcher, window list, app launcher, Alt-Tab switcher, notifications daemon (`org.freedesktop.Notifications`), volume keys + OSDs (`org.kde.osdService`), desktop wallpaper, and power menu. *(Clipboard history isn't in any of the three yet — Klipper lives in `plasmashell`, so it waits on [`0100`](plans/0100-system-tray.md) §2.2.)*
- **Core KDE helpers:** PowerDevil (idle dimming/suspend, battery warnings, backlight/DDC brightness) and `polkit-kde-agent`.
- **Toolkit themes (`themes/`):** GTK 3/4 stylesheets, Zee icon theme, and KDE color scheme (plus Aurorae decoration on KWin).
