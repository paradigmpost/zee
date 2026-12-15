# 0110 — Upstreaming fork patches

Status: **open, needs the user's go-ahead for each PR.** Renumbered from 0002 on 2026-12-15, so the sub-0100 plans can close once "Zee (niri)" and "Zee (KWin)" (`0005`) work; patches zee needs before then (like `ext-session-lock-v1`) are carried in the forks meanwhile. PR texts go in `prs/` for review; nothing is opened upstream without approval.
The patch stacks themselves are listed in `0000-gpui-shell.md` §3.1 (keep that list current); this plan is about getting them out of our forks.

## GPUI (`paradigmpost/gpui` `zee-trunk` → `zed-industries/gpui`)

| Patch | Upstream angle |
|---|---|
| Use xdg-output logical geometry for Wayland displays | Replaces the stale zed#58106 (which divides by the scale twice); generic bug fix for fractional scaling and rotation |
| Give popup positioners the window geometry size on resize | Bug fix: popups with a client inset grew on every resize |
| Apply popup resizes requested before the first configure | Bug fix: content-sized popups kept their initial size on niri |
| Add `PlatformDisplay::name` | Small API: the `wl_output` name; other platforms return `None` |
| Add `Window::set_keyboard_interactivity` | Small API for layer-shell windows, next to `set_exclusive_zone` |
| (future) `ext-session-lock-v1` | Needed for the niri lock screen (`0001` §2) |

## Zed (`paradigmpost/zed` `zee-trunk` → `zed-industries/zed`)

| Patch | Upstream angle |
|---|---|
| `ui: Add ContextMenu::max_height` | A menu in a window sized to it can't use a fraction of the window's height |
| Use `paradigmpost/gpui` for GPUI | Fork plumbing; never upstream |

## How

1. One PR per patch, smallest first, each with its tests.
2. Draft each description in `prs/`, get the user's OK, then open it.
3. When one merges, drop it from our stack at the next bump (0000 §3.1 "Bumping").

## Open question (from 0000 §7)

Carry patches indefinitely, or push harder upstream? Decide per patch once the first PRs get responses.
