# zee

A Wayland desktop shell (panel, launcher, notifications, OSDs, lock screen) built with [GPUI](https://github.com/zed-industries/gpui) and styled to look like [Zed](https://zed.dev). It targets KWin first and niri second.

Status: Phase 0 (spike). See [`plans/`](plans/), starting with [`plans/0000-gpui-shell.md`](plans/0000-gpui-shell.md).

## Building

```sh
cargo build
```

Requires Rust 1.100 (the toolchain of the pinned Zed tag; see `rust-toolchain.toml`). The first build fetches the Zed repository, which is large.

### Dependency patches

Zed's root `Cargo.toml` replaces some crates.io dependencies with forks or unreleased commits (`[patch.crates-io]`). Cargo only applies `[patch]` from the top-level workspace being built, so Zed's patches don't reach a project that depends on Zed crates through git. We repeat the ones GPUI's dependency tree needs, at the **same revs as Zed's `Cargo.toml` at the pinned tag**:

| Crate | Source | Why Zed patches it |
|---|---|---|
| `calloop` | `zed-industries/calloop` fork | The event loop under GPUI's Linux platform layer (Wayland/X11). Zed carries fixes in its own fork. |
| `async-task` | `smol-rs/async-task`, unreleased commit | A waker-identity fix ([smol-rs/async-task#108](https://github.com/smol-rs/async-task/pull/108)) that GPUI's executor relies on; kept until it's released. |
| `async-process` | `zed-industries/async-process` fork | Zed's fork of the process-spawning crate used by GPUI's dependency tree. |
| `khronos-egl` | `zed-industries/khronos-egl` fork | Avoids a panic when a failed EGL call reports `EGL_SUCCESS` ([timothee-haudebourg/khronos-egl#37](https://github.com/timothee-haudebourg/khronos-egl/pull/37)). |

Zed patches other crates too (`livekit`, `webrtc-sys`, `tree-sitter-language`, `notify`, `cpal`, …), but none of them are in our dependency tree, so we leave them out.

**On every Zed pin bump**, compare our `[patch.crates-io]` with Zed's at the new tag: update the revs, add any new patch for a crate we depend on, and drop any Zed has dropped. `cargo tree -i <crate>` shows whether we depend on a crate at all.

## Running in a nested compositor

```sh
cargo build
script/nested kwin                 # one output
script/nested kwin --outputs 2     # one panel per output
script/nested niri
```

Each run gets its own D-Bus session bus, so it doesn't interfere with the real desktop. Set `ZEE_ASSETS_DIR` to a directory with `icons/` and `fonts/` folders (for now, the `assets/` of a Zed v1.32.0 checkout) to render Zed's icons and UI font.

To script a session, pass a command after `--`. It runs inside the nested compositor:

- **Input:** `target/debug/zee-dev-input move 1262 16 click sleep 500 key 1` (pointer and keys on KWin; pointer only on niri, which also needs `--extent WxH`). Run `zee-dev-input` without arguments for usage.
- **Screenshots:** on KWin, `spectacle -b -n -f -o shot.png`. On niri, `niri msg action screenshot-screen`, with `screenshot-path` set in a config passed via `niri -c`.

## Licensing

zee's source code is licensed under GPL-3.0-or-later. See [`LICENSE-GPL`](LICENSE-GPL).

zee depends on Zed's `ui` and `theme` crates (GPL-3.0-or-later) and on GPUI (Apache-2.0).

License information for third-party dependencies must be correctly provided for the license checks to pass (there is no CI yet).

We use [`cargo-about`](https://github.com/EmbarkStudios/cargo-about) to comply with open source licenses automatically. `script/check-licenses` checks our own crates, and `script/generate-licenses` produces the third-party notices. If either fails, check the following:

- **A crate you've created reports a missing license.** Inherit the workspace's `license` and `publish` in its `Cargo.toml` (`license.workspace = true`, `publish.workspace = true`), and add a `LICENSE-GPL` symlink to the root copy in the crate's directory.
- **A dependency reports `failed to satisfy license requirements`.** First determine what license the project has and whether it's compatible with GPL-3.0-or-later. If you're unsure, ask a lawyer. Once you've verified that it's acceptable, add its SPDX identifier to the `accepted` array in `script/licenses/zee-licenses.toml`.
- **`cargo-about` can't find the license for a dependency.** Add a clarification at the end of `script/licenses/zee-licenses.toml`, as specified in the [cargo-about book](https://embarkstudios.github.io/cargo-about/cli/generate/config.html#crate-configuration).
