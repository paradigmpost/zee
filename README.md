# zee

A Wayland desktop shell built with [GPUI](https://github.com/zed-industries/gpui) and styled like [Zed](https://zed.dev). KWin first, niri second.

- Why: [`VISION.md`](VISION.md)
- What and how: [`plans/`](plans/), starting with [`0000-gpui-shell.md`](plans/0000-gpui-shell.md)
- Working on it (agents too): [`AGENTS.md`](AGENTS.md)

## Building and running

```sh
cargo build
script/nested kwin --outputs 2    # or: script/nested niri
script/ui-test                    # scripted UI tests on nested KWin and niri
```

Layout: `crates/` is zee itself. The rest are optional packages, each with its own installer (`--uninstall` removes it):
- `plasma/session/`, `script/install-session`: an opt-in "Plasma (zee)" login with zee as the shell (plan 0000 Phase 1).
- `niri/session/`, `script/install-niri-session`: an opt-in "Zee (niri)" login, niri with zee as the shell and no Plasma (plan 0005). Your settings for it go in `~/.config/zee/niri.kdl`.
- `themes/`, `script/install-toolkit-themes`: Zed's look for apps zee doesn't draw, in any session: GTK 3 and libadwaita colors and window buttons, a KDE color scheme, KWin window decoration, window-control icons, and Plasma Global Theme "Zee" (plan 0003 §2).

`script/nested` runs zee in a nested compositor with its own D-Bus session. Scripted input and screenshots: plan 0000 §3.7. System packages for building and running: [`SYS_DEPS.md`](SYS_DEPS.md).

## Gotchas

- **Zed and GPUI come from our forks** (`paradigmpost/zed`, `paradigmpost/gpui`, branch `zee-trunk`; the Zed fork depends on the GPUI fork); see plan 0000 §3.1. `Cargo.lock` pins their commits: after pushing to a fork, run `cargo update -p gpui -p ui`.
- **`[patch.crates-io]` mirrors Zed's.** Cargo ignores a dependency's `[patch]`, so re-sync ours from Zed's `Cargo.toml` on every Zed bump.
- **Never run a nested compositor except through `script/nested`:** it gives the session a throwaway home; otherwise nested KWin rewrites your real `~/.config`.
- **Arch's `rust` package is the toolchain** (no rustup), so `rust-toolchain.toml` is documentation. A compiler upgrade rebuilds everything.

## Licensing

zee's source code is licensed under GPL-3.0-or-later; see [`LICENSE-GPL`](LICENSE-GPL). It depends on Zed's `ui` and `theme` crates (GPL-3.0-or-later) and on GPUI (Apache-2.0).

License information for third-party dependencies must be correctly provided for the license checks to pass. We use [`cargo-about`](https://github.com/EmbarkStudios/cargo-about) (`script/generate-licenses`), and `script/check-licenses` checks our own crates. If a check fails:

- **A crate you created has no license.** Use `license.workspace = true` and `publish.workspace = true`, and add a `LICENSE-GPL` symlink to the root copy.
- **A dependency fails license requirements.** Determine its license and whether it's compatible with GPL-3.0-or-later (if unsure, ask a lawyer), then add its SPDX identifier to `accepted` in `script/licenses/zee-licenses.toml`.
- **`cargo-about` can't find a dependency's license.** Add a clarification to `script/licenses/zee-licenses.toml`, per the [cargo-about book](https://embarkstudios.github.io/cargo-about/cli/generate/config.html#crate-configuration).
