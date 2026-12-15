# 0800 — Title bars: one style, and none when maximized

Status: **open, not started.** Written 2026-12-15, after the first days in a real "Plasma (zee)" session.

![Three title bars in one zee session](0800-title-bars.png)

## Problem

A zee session shows three kinds of title bar side by side (screenshot):

1. **Top: drawn by the app**, GNOME-style (GTK/libadwaita client-side decorations, e.g. Ghostty's default): round buttons.
2. **Middle: drawn by KWin** (server-side) with the KDE decoration theme, Breeze by default: chevron minimize/maximize, ×.
3. **Bottom right: Zed's own**, which puts its toolbar in the title bar: –, □, ×, next to its toolbar buttons.

The shell is Zed-styled, so (2) should look like (3), and (1) should match as far as its toolkit allows. Maximized windows shouldn't show a title bar at all: the panel already shows the focused window's title.

## Who draws what

| Windows | Drawn by | What zee can do |
|---|---|---|
| Qt/KDE apps, XWayland apps, and anything that asks for server-side decorations | KWin, through a decoration plugin (KDecoration3) | Restyle them all; hide them when maximized |
| GTK3/GTK4/libadwaita apps | The app (GTK4 never uses server-side decorations) | Only through the GTK theme or app settings; can't hide them |
| Zed, other GPUI apps, browsers with their own tab strip | The app | Nothing, and nothing needed: Zed is the target style |
| Apps with a setting (Ghostty `window-decoration = server`, Firefox/Zen "title bar" option) | Either | A per-app note in the docs, not code |

On niri, the compositor draws no title bars at all (`prefer-no-csd`, plus its own focus ring), so only the client-side rows apply there. This is a KWin-only feature: a gray-list item under `0000` §4.

## Hiding title bars when maximized (KWin)

- KWin has a global option for this (`BorderlessMaximizedWindows` in `kwinrc` `[Windows]`). But KDE keeps one config for every session, so setting it would change the normal Plasma login too.
- Better: do it at runtime from the KWin script that zee sessions already load (`session/zee-shortcuts.js`, loaded only by `zee-session-shortcuts take`). Watch each window's maximize state and set `window.noBorder` while it's fully maximized. Unloading the script on `restore` then puts the borders back.
- Check: windows that set `noBorder` themselves stay as they were; a window un-maximized by dragging gets its border back; quick tiling (half-screen) keeps its title bar.

## Styling KWin's title bars like Zed

Options, from the most control to the least:

1. **A KDecoration3 plugin** (C++, like Breeze): full control (button shapes, hover states, Zed's colors and font from the same theme JSON as zee), fast. It costs a small C++ library to build and install alongside zee.
2. **An Aurorae theme** (SVG + `metadata`/`rc` files, no code): simpler to make, slower to render, and limited to what its SVGs can express. Enough for colors, button glyphs and sizes.
3. **Breeze with a color scheme:** the least work. Zed's colors, Breeze's shapes; probably not close enough to (3) in the screenshot.

Either way, a zee session should apply it at runtime and give the old one back on `restore`, as with shortcuts and effects. The decoration is a `kwinrc` setting (`[org.kde.kdecoration2] library`/`theme`, then `org.kde.KWin /KWin reconfigure`), so this does write the shared config. It needs the same save-and-restore care that `zee-session-shortcuts` takes, or a deliberate decision to use the theme in normal Plasma too.

Start with 2 (Aurorae) to settle the look, and move to 1 if it falls short.

## GTK apps

- A GTK stylesheet (`~/.config/gtk-4.0/gtk.css`, `gtk-3.0/gtk.css`) can restyle libadwaita's header bar and buttons. That file is shared with every session too, so it's a user choice to install, not something a zee session applies by itself.
- Per-app settings that switch to server-side decorations (Ghostty's `window-decoration = server`, and others) give KWin's styled bar, and with it the hide-when-maximized behavior. List the known ones in the docs.

## Done when

- In a zee session on KWin, maximized windows with server-side decorations show no title bar, and get it back when un-maximized. Normal Plasma is unaffected.
- KWin's title bars use a Zed-styled decoration that matches Zed's own title bar closely enough to sit next to it.
- The GTK route is documented, and a stylesheet is offered if it's worth having.
- A UI test covers hiding when maximized, if nested KWin can show it: maximize a `zee-dev-window` and check its frame geometry through KWin scripting.
