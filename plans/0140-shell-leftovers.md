# 0140 — Small leftovers from the first shell plan

Status: **open; none of these block anything.** Collected from `0000-gpui-shell.md` when it was closed (2026-12-15); renumbered from `0004` on 2026-12-16 so `00xx` closes with standalone sessions and CI lands before packaging (`0250`). Take each item when it's needed, or when there's an afternoon for it.

## Launch with an activation token

`launcher/exec.rs` starts apps without an xdg-activation token (`xdg_activation_v1`). The app gets no `XDG_ACTIVATION_TOKEN`, and KWin's focus-stealing prevention may then not raise its first window. Ask the compositor for a token (tied to the launcher's last input serial) and pass it in the environment, as Plasma's launcher does. The notifications plan needs the same for `ActivationToken` (`0300`).

## Closing windows

`0000` §3.3 listed "close" in the minimum backend, but `Request` has only `FocusWindow`, `ActivateWorkspace` and `SetNightLight`. Add `CloseWindow` (KWin: `org_kde_plasma_window.close`; niri: the `CloseWindow` action by id). Then use it in the window list (a close button on hover, middle-click) and maybe in the switcher (a key, as KWin's has).

## CI

There's no CI yet; `0000` §3.4 assumed one for the license check. On push and on pull requests, run:
- `script/check-licenses` and `script/generate-licenses`, so a dependency with an unaccepted or unknown license fails the build;
- `cargo fmt --check`, `cargo clippy`, `cargo test`.

The UI tests (`script/ui-test`) need a real Wayland session to host the nested compositors, so they stay a local check until a headless one is worth setting up (KWin's `--virtual` backend, niri's headless backend).

## Accessibility

An open question since `0000`: how far GPUI's AccessKit support on Linux goes, and whether KWin's and niri's screen-reader support covers layer-shell surfaces. Find out before the shell grows much further, so that keyboard navigation and labels are designed in rather than retrofitted.
