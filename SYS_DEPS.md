# System dependencies

What the machine itself needs, beyond the crates Cargo fetches: a starting point for packaging. Package names are Arch's.

## Runtime

| Package | Why |
|---|---|
| `kwin` (6.8+) or `niri` (26.04+) | The compositor zee runs under: layer-shell, xdg-popup. |
| `wayland` | `libwayland-client`, loaded at startup. |
| `libxkbcommon` | Keyboard keymaps; linked. |
| `vulkan-icd-loader` + a Vulkan driver (`vulkan-intel`, `vulkan-radeon`, `nvidia-utils`, …) | GPUI renders with wgpu on Vulkan. |
| `mesa` / `libglvnd` | EGL; wgpu loads it while probing backends. |
| `dbus` (session bus) | Portals and accessibility (AccessKit/AT-SPI); later, every system service. |
| `ttf-ibm-plex` | UI font: Zed's `.ZedSans` is IBM Plex Sans. Also the lock screen's (Qt QML, plan 0001 §2). |
| `ttf-lilex` | Monospace font: Zed's `.ZedMono` is Lilex (shortcut hints, some labels). |
| `wireplumber` (with PipeWire) | `wpctl`: the volume keys and their OSD (plan 0001 §3). |
| `xdg-terminal-exec` (optional) | The launcher runs `Terminal=true` apps through it; without it they don't launch. |

### In a Plasma session (KWin)

For the "Plasma (zee)" login (`script/install-session`). zee replaces only plasmashell, so the rest of Plasma is still needed.

| Package | Why |
|---|---|
| `plasma-workspace` | `startplasma-wayland`, which `zee-session` runs, and the Plasma services zee keeps (plan 0000 Phase 1). |
| `kde-gtk-config` | Syncs Plasma's appearance into GTK apps: colors, fonts, icons, cursor, the title-bar button layout and the KWin decoration's buttons. Without it GTK apps fall back to GNOME's defaults, e.g. Zen's title bar (plan 0003). |

### For the Plasma theme

For `script/install-plasma-theme` (`plasma/theme/`), which also needs a Plasma session to use it.

| Package | Why |
|---|---|
| `python` | `plasma/theme/generate` turns zee's theme tokens into the color scheme and decoration (stdlib only). |

Icons are compiled in (`lucide-static-svg`); there are no runtime asset files.

## Build

| Package | Why |
|---|---|
| `rust` (1.100+) | Arch's toolchain; no rustup (see README). |
| `gcc` | Linker and C compiler for `-sys` crates. |
| `pkgconf` | How `-sys` crates find the libraries below. |
| `git` | Git dependencies (our Zed and GPUI forks); `.cargo/config.toml` fetches with the git CLI. |
| `freetype2`, `fontconfig` | Linked by `font-kit` at build time. |
| `libxkbcommon`, `wayland` | Headers and pkg-config files (shipped in the runtime packages on Arch). |

## Development and testing

| Package | Why |
|---|---|
| `kwin`, `niri` | Nested compositors for `script/nested`. |
| `dbus` | `dbus-run-session` gives each nested session its own bus. |
| `spectacle` | Screenshots inside nested KWin (plan 0000 §3.7). |
| `qt6-tools` | `qdbus6`: UI tests drive KWin over D-Bus (e.g. creating virtual desktops). |
| `python-gobject`, `gtk3`, `gtk4`, `libadwaita` | `tests/ui/gtk-window`: GTK3 and libadwaita windows that draw their own title bar, for `tests/ui/plasma-theme.sh`. |
| `qt6-declarative` | `qml`, which renders the lock screen in `tests/lockscreen/preview` and `tests/ui/lockscreen.sh`. |
| `cargo-about` 0.8.2 (`cargo install`) | `script/generate-licenses`. |
