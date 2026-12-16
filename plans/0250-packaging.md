# 0250 — Packaging

Status: **later** (split out of [`0005-standalone-sessions.md`](0005-standalone-sessions.md) on 2026-12-16; waits on `0005` standalone sessions settling and CI in [`0140-shell-leftovers.md`](0140-shell-leftovers.md)).

## Goal

Package zee so it can be installed cleanly through the system package manager (Arch `PKGBUILD`s first, starting from [`SYS_DEPS.md`](../SYS_DEPS.md)) instead of manual `script/install-*` runs and printed `sudo` commands.

## Split packages

One package per piece (discussed 2026-12-15), so a user installs only what they use:
- **`zee`:** the shell binary, compiled assets, and generated third-party license notices (`script/generate-licenses`).
- **`zee-niri`:** `niri/session/` (session `.desktop` in `/usr/share/wayland-sessions/`, `/etc/pam.d/zee-lock`, systemd user units, default `niri.kdl`, `zee-portals.conf`).
- **`zee-kwin`:** the standalone KWin session from `0005` Order 2 (session `.desktop`, systemd user units, QML lock screen shell package, KWin script).
- **`zee-plasma`:** `plasma/session/`, if "Plasma (zee)" is kept after `0005` Order 3.
- **`zee-themes`:** `themes/` (GTK stylesheets, Zee icon theme, KDE color scheme, Aurorae decoration, Plasma Global Theme).
- **`zee-sddm`:** the SDDM theme from [`0150-sddm-theme.md`](0150-sddm-theme.md) (`/usr/share/sddm/themes/zee/`, `/etc/sddm.conf.d/zee.conf`).

## Notes

- Keep `script/install-*` for local development installs into `$HOME`; packages install the same artifacts into `/usr` and `/etc` with system paths (`@BINDIR@=/usr/bin`, etc.).
- Wait until CI (`0140`) checks `cargo fmt`, `cargo clippy`, `cargo test`, and `script/check-licenses` / `script/generate-licenses`, and until `0005`'s session files stop moving around.
- Cross-check every `depends` / `optdepends` entry against [`SYS_DEPS.md`](../SYS_DEPS.md).

## Done when

- Split packages build cleanly in a clean chroot / container, install on Arch without manual `sudo` steps, and pass basic smoke checks.
