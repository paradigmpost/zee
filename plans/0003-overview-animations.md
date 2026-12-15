# 0003 — Overview, Exposé, window animations

Status: **deferred.** Moved out of `0000-gpui-shell.md` §6 on 2026-12-15, unchanged. Comes after `0001`: the KWin part needs its theme-token export.
Related: `0400-kwin-qml-alt-tab.md` (another QML-on-KWin idea), `0001-lock-osd-polish.md` §1 (tokens).

These need code inside the compositor, so the approach differs per compositor:

- **KWin:** write the overview as a **QML KWin effect** (Plasma 6 declarative effects: `metadata.json` + `contents/ui/main.qml`; `WindowHeap` from `org.kde.kwin.private.effects` arranges the windows). Window animations are also KWin effects. Style them with the theme-export tokens from §3.1. This isn't GPUI, so the look is matched by hand.
- **niri:** use niri's built-in overview, themed through config, plus custom GLSL shaders for open/close/resize. A custom overview means forking niri (Rust/Smithay) and adding a private protocol so the GPUI shell draws controls around compositor-rendered thumbnails.
- **Overview drawn by GPUI itself** (portable in theory): needs live window capture. KWin has declined the standard `ext-image-copy-capture-v1` and uses KDE screencast + PipeWire instead, and GPUI has no way on Linux to display dmabuf/PipeWire frames. Treat this as research, not a plan.

Design the shell so "overview" is a **per-compositor plug-in point** from the start, even though nothing fills it yet.
