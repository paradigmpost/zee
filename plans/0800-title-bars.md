# 0800 — Title bars: one style, and none when maximized

Status: **open, not started.** Written 2026-12-15, after the first days in a real "Plasma (zee)" session.

![Three title bars in one zee session](0800-title-bars.png)

## Problem

A zee session shows three kinds of title bar side by side (screenshot):

1. **Top: Zen**, drawn by the app (Firefox-style client-side decorations, with its tabs in the title bar). Its buttons follow the GTK settings, which here are GNOME's defaults (see "Findings").
2. **Bottom left: Ghostty**, drawn by KWin (server-side) with the KDE decoration theme, Breeze by default: chevron minimize/maximize, ×.
3. **Bottom right: Zed**, drawn by the app: its toolbar sits in the title bar, then –, □, ×.

The shell is Zed-styled, so (2) should look like (3), and (1) should match as far as its toolkit allows. Maximized windows shouldn't show a title bar at all: the panel already shows the focused window's title.

## Findings (2026-12-15)

Checked on this machine, in a zee session:

- **Ghostty (1.4) uses KWin's title bar.** Its default `window-decoration = auto` picks server-side decorations on KDE. The session tells apps it's KDE (`DesktopNames=KDE` in `zee-plasma.desktop`, so `XDG_CURRENT_DESKTOP=KDE`). Its `gtk-titlebar` setting only matters with client-side decorations.
- **Zen does follow the system's GTK settings. The settings are GNOME's defaults:**
  - The GTK theme is `Adwaita`, and the button layout is `appmenu:minimize,close` (`gsettings`, `org.gnome.desktop.interface` / `org.gnome.desktop.wm.preferences`). That's why its bar has a menu, minimize and close, and no maximize, as in the screenshot.
  - `~/.config/gtk-3.0/settings.ini` is empty. Plasma normally keeps the GTK settings in step with its own (theme, buttons, fonts, cursor) through `kde-gtk-config` and the `breeze-gtk` theme; neither is installed here.
  - Zen draws in its title bar because of Firefox's default (`browser.tabs.inTitlebar`). With it off, KWin draws Zen's bar instead.
- **Zed draws its own title bar**, as expected.
- KWin's `getWindowInfo` reports `noBorder: false` for client-side and server-side windows alike, so it can't tell them apart. To check a window, look at its title bar's buttons, or at `WAYLAND_DEBUG` output for `xdg_toplevel_decoration` / `org_kde_kwin_server_decoration`.
- Side finding: KWin lists zee's own surfaces among its normal windows (two entries with `resourceClass: zee`, `type: 0`, no caption). zee's window list leaves them out already, but other tools (KRunner's window search, task switchers) may not. Worth a look when this plan is picked up.

## Who draws what

| Windows | Drawn by | What zee can do |
|---|---|---|
| Qt/KDE apps, XWayland apps, and apps that ask for server-side decorations (Ghostty by default on KDE) | KWin, through a decoration plugin (KDecoration3) | Restyle them all; hide them when maximized |
| GTK3/GTK4/libadwaita apps that draw their own | The app, following the GTK theme and button layout | Only through GTK's settings (shared with every session) or app settings; can't hide them |
| Firefox-based browsers (Zen) | The app, with the tab strip in the title bar; buttons follow GTK's settings | Same as GTK; or turn off tabs in the title bar (`browser.tabs.inTitlebar = 0`) to get KWin's bar |
| Zed, other GPUI apps | The app | Nothing, and nothing needed: Zed is the target style |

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

- First, the settings. Today they're GNOME's defaults, because nothing in Plasma writes them. Either install `kde-gtk-config` (and `breeze-gtk`), which gives GTK apps Plasma's look and button layout in every session, or have zee set them. Setting them means `gsettings` and `settings.ini`, which are shared with every session, so it's the same save-and-restore question as the decoration. The button layout alone (e.g. `:minimize,maximize,close`) would already make Zen's bar match the others.
- A GTK stylesheet (`~/.config/gtk-4.0/gtk.css`, `gtk-3.0/gtk.css`) can restyle libadwaita's header bar and buttons. That file is shared with every session too, so it's a user choice to install, not something a zee session applies by itself.
- Per-app settings that switch to server-side decorations (Ghostty already does on KDE; Zen and Firefox: turn off tabs in the title bar) give KWin's styled bar, and with it the hide-when-maximized behavior. List the known ones in the docs.

## Done when

- In a zee session on KWin, maximized windows with server-side decorations show no title bar, and get it back when un-maximized. Normal Plasma is unaffected.
- KWin's title bars use a Zed-styled decoration that matches Zed's own title bar closely enough to sit next to it.
- The GTK route is documented, and a stylesheet is offered if it's worth having.
- A UI test covers hiding when maximized, if nested KWin can show it: maximize a `zee-dev-window` and check its frame geometry through KWin scripting.
