# System dependencies

What the machine itself needs, beyond the crates Cargo fetches: a starting point for packaging. Package names are Arch's.

## Runtime

Each table says what's **required** for that part and what's **optional** (it works without, minus what the row says).

| Package | Needed | Why |
|---|---|---|
| `kwin` (6.8+) or `niri` (26.04+) | required | The compositor zee runs under: layer-shell, xdg-popup. |
| `wayland` | required | `libwayland-client`, loaded at startup. |
| `libxkbcommon` | required | Keyboard keymaps; linked. |
| `vulkan-icd-loader` + a Vulkan driver (`vulkan-intel`, `vulkan-radeon`, `nvidia-utils`, …) | required | GPUI renders with wgpu on Vulkan. |
| `mesa` / `libglvnd` | required | EGL; wgpu loads it while probing backends. |
| `dbus` (session bus) | required | zee's commands (`zee msg`), notifications, portals and accessibility (AccessKit/AT-SPI). |
| `ttf-ibm-plex` | required | UI font: Zed's `.ZedSans` is IBM Plex Sans. Also the lock screen's (Qt QML, plan 0001 §2). |
| `ttf-lilex` | required | Monospace font: Zed's `.ZedMono` is Lilex (shortcut hints, the lock screen's clock). |
| `wireplumber` (with PipeWire) | optional | `wpctl`: the volume keys and their OSD (plan 0001 §3). Without it the volume commands log an error. |
| `xdg-terminal-exec` | optional | The launcher runs `Terminal=true` apps through it; without it they don't launch. |

Icons are compiled in (`lucide-static-svg`); there are no runtime asset files.

### The "Plasma (zee)" login

For `script/install-session` (`plasma/session/`). zee replaces only plasmashell, so the rest of Plasma is still needed.

| Package | Needed | Why |
|---|---|---|
| `plasma-workspace` | required | `startplasma-wayland`, which `zee-session` runs, and the Plasma services zee keeps (plan 0000 Phase 1). |
| `kscreenlocker` | required (a `kwin` dependency) | Locks the screen and shows zee's lock screen (plan 0001 §2). |
| `kde-gtk-config` | optional | Carries Plasma's settings to GTK apps: icon theme, fonts, cursor, title-bar button layout, GTK theme. Without it GTK apps keep GNOME's defaults (plan 0003). zee's GTK colors don't depend on it (next section). |

### The "Zee (KWin)" session

For `script/install-kwin-session` (`kwin/session/`): KWin with zee as the shell, no Plasma session (plan 0005 Order 2).

| Package | Needed | Why |
|---|---|---|
| `kwin` (6.8+) | required | `kwin_wayland_wrapper --xwayland`, global shortcuts (`kglobalaccel`), and built-in `kscreenlocker` (zee's QML lock screen, plan 0001 §2). |
| `polkit-kde-agent` | required | The password prompt for admin actions (`zee-kwin-polkit.service`); runs without Plasma. |
| `powerdevil` | required | Idle dimming, DPMS, suspend, lid/power buttons, brightness keys and OSD (`zee-kwin-powerdevil.service`); runs without Plasma. |
| `xdg-desktop-portal-kde` | required | Screen sharing, file pickers and settings on KWin (D-Bus activated under `XDG_CURRENT_DESKTOP=KDE`). |
| `plasma-integration` | optional | Qt apps follow KDE settings (`QT_QPA_PLATFORMTHEME=kde`, plan 0007). |
| `knighttime` | optional | Night Light schedule (`zee-kwin-knighttimed.service`, skipped if absent). |

### The "Zee (niri)" session

For `script/install-niri-session` (`niri/session/`): niri with zee as the shell, no Plasma (plan 0005).

| Package | Needed | Why |
|---|---|---|
| `niri` (26.04+) | required | The compositor; its `niri.desktop` session isn't used, but `niri-shutdown.target` is. |
| `polkit-kde-agent` | required | The password prompt for admin actions (`zee-niri-polkit.service`); runs without Plasma. |
| `powerdevil` | required | Idle dimming and suspend, lid and power buttons, brightness (`zee-niri-powerdevil.service`); runs without Plasma (idle/sleep locking is handled by zee). |
| `pam` | required | The lock screen's password check (`/etc/pam.d/zee-lock`, printed by the installer). Part of `base`. |
| `xdg-desktop-portal-gnome`, `xdg-desktop-portal-gtk` | required | The portals `zee-portals.conf` picks: screen sharing, file pickers, settings. |
| `plasma-integration` | optional | Qt apps follow the KDE settings (colors, icons, fonts, dark or light): the session sets `QT_QPA_PLATFORMTHEME=kde` (plan 0007). Without it they keep Qt's plain look. |
| `gnome-keyring` | optional | The secrets portal `niri-portals.conf` names. |
| `xdg-terminal-exec` | optional | Mod+T opens the user's terminal through it (also the launcher's terminal apps, above). |
| `xwayland-satellite` | optional | X11 apps: niri starts it when an X11 app needs it. |
| `playerctl` | optional | The media keys (play, pause, next) until zee has its own (plan 0100). |

### Toolkit themes

For `script/install-toolkit-themes` (`themes/`): zee's look for apps zee doesn't draw. Usable in any session.

| Package | Needed | Why |
|---|---|---|
| `python` | required (to install) | `themes/generate` turns zee's theme tokens into the files below (stdlib only). |
| `breeze-icons` | required (for the icons) | The "Zee" icon theme holds only window controls and inherits the rest from Breeze Dark. |
| `aurorae` | required (for the decoration; a `kwin` dependency) | Draws the "Zee" KWin window decoration. |
| `plasma-workspace` | optional | Only to pick everything at once as the "Zee" Global Theme; the color scheme, decoration and icons can also be picked one by one. |
| `adw-gtk-theme` | optional | `adw-gtk3-dark`, the GTK 3 theme that reads libadwaita's color names, so GTK 3 apps take zee's colors as libadwaita apps do. Without it GTK 3 apps keep GTK's built-in Adwaita colors; only their window buttons change. |
| `libadwaita`, `gtk4`, `gtk3` | — | Not needed by zee: the stylesheets apply to whichever GTK apps are installed. |

## Build

All required.

| Package | Why |
|---|---|
| `rust` (1.100+) | Arch's toolchain; no rustup (see README). |
| `gcc` | Linker and C compiler for `-sys` crates. |
| `pkgconf` | How `-sys` crates find the libraries below. |
| `git` | Git dependencies (our Zed and GPUI forks); `.cargo/config.toml` fetches with the git CLI. |
| `freetype2`, `fontconfig` | Linked by `font-kit` at build time. |
| `libxkbcommon`, `wayland` | Headers and pkg-config files (shipped in the runtime packages on Arch). |
| `pam`, `clang-libs` | `pam-client` (the niri lock screen) generates its libpam bindings with bindgen, which loads libclang. |

## Development and testing

| Package | Needed | Why |
|---|---|---|
| `kwin`, `niri` | either; both to run the whole suite | Nested compositors for `script/nested`. |
| `dbus` | required | `dbus-run-session` gives each nested session its own bus. |
| `spectacle` | required (KWin tests) | Screenshots inside nested KWin (plan 0000 §3.7). |
| `qt6-tools` | required (KWin tests) | `qdbus6`: UI tests drive KWin over D-Bus (e.g. creating virtual desktops). |
| `python-gobject`, `gtk3`, `gtk4`, `libadwaita` | required (`toolkit-themes`) | `tests/ui/gtk-window`: GTK3 and libadwaita windows that draw their own title bar, for `tests/ui/toolkit-themes.sh`. |
| `adw-gtk-theme` | optional | `tests/ui/toolkit-themes.sh` runs its GTK 3 window on `adw-gtk3-dark` when installed, else on GTK's built-in Adwaita. |
| `qt6-declarative` | required (lock-screen tests) | `qml`, which renders the lock screen in `tests/lockscreen/preview` and `tests/ui/lockscreen.sh`. |
| `cargo-about` 0.8.2 (`cargo install`) | optional | `script/generate-licenses`, only when dependencies change. |
