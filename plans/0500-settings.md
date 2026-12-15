# 0500 — Settings

Status: **later.** A list of things to make configurable once a settings system exists (`0001` §6 already mentions settings for theme and density). The defaults below are what ships today.

## Alt-Tab (`switcher.rs`)
- Which windows: all workspaces (default) or only the current one; per output or all outputs.
- Whether minimized windows are listed (default: yes, dimmed).
- Whether windows that skip the taskbar are listed (default: no). A separate "skip switcher" flag if KWin's turns out to matter.
- What a `switcher-next` with no modifier held does (default: switch straight to the previous window, the quick-tap rule).

## Window list (`window_list.rs`)
- The same window filters as Alt-Tab, kept separate from them.
- Which row is selected on open (default: the focused window).

## Launcher (`launcher/`)
- Launch history: whether to keep it, persisting it across restarts (in memory only today), how much it affects ranking (up to 30% today), and clearing it.
- Whether the launcher closes when it loses keyboard focus (default: yes).

## Title bars (`0003` §1)
- Hide KWin title bars on maximized windows in zee sessions (default: on). Stored in the zee KWin script's own `kwinrc` section, so normal Plasma never sees it.
