# 0003 — Title bars: one style, and none when maximized

Status: **open.** Written 2026-12-15, after the first days in a real "Plasma (zee)" session. Renumbered from 0800 the same day (the overview took 0800: not planned for now).
Order (decided 2026-12-15): §1 first, on its own. §2 comes after the theme-token export (`0001` §1), and ships in one look-and-feel package with the lock screen (`0001` §2).

![Three title bars in one zee session](0003-title-bars.png)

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
  - `~/.config/gtk-3.0/settings.ini` was empty. Plasma keeps the GTK settings in step with its own through `kde-gtk-config`, which wasn't installed. It is now, and it's in `SYS_DEPS.md`. It syncs Plasma's colors, fonts, icons, cursor, the button layout and even the KWin decoration's buttons into GTK apps. It isn't Breeze: `breeze-gtk` is a separate GTK theme, which we don't want.
  - Zen draws in its title bar because of Firefox's default (`browser.tabs.inTitlebar`). With it off, KWin draws Zen's bar instead.
- **Zed draws its own title bar**, as expected.
- KWin reports `noBorder: false` for windows that draw their own title bar as well as for those it decorates. It even lets a script set the flag on them, with no visible effect. What tells them apart is the frame: a KWin title bar makes `frameGeometry` taller than `clientGeometry`, which scripts can read. From outside, `getWindowInfo`'s `height` is the frame height. KWin also draws a title bar on windows that use no decoration protocol at all; only an app that says "client-side" draws its own.
- Side finding: KWin lists zee's own surfaces among its normal windows (two entries with `resourceClass: zee`, `type: 0`, no caption). zee's window list leaves them out already, but other tools (KRunner's window search, task switchers) may not. Now `0006`: they're zee's background and panel surfaces, and only KWin's window search shows them.

## Who draws what

| Windows | Drawn by | What zee can do |
|---|---|---|
| Qt/KDE apps, XWayland apps, and apps that ask for server-side decorations (Ghostty by default on KDE) | KWin, through a decoration plugin (KDecoration3) | Restyle them all; hide them when maximized |
| GTK3/GTK4/libadwaita apps that draw their own | The app, following the GTK theme and button layout | Only through GTK's settings (shared with every session) or app settings; can't hide them |
| Firefox-based browsers (Zen) | The app, with the tab strip in the title bar; buttons follow GTK's settings | Same as GTK; or turn off tabs in the title bar (`browser.tabs.inTitlebar = 0`) to get KWin's bar |
| Zed, other GPUI apps | The app | Nothing, and nothing needed: Zed is the target style |

On niri, the compositor draws no title bars at all (`prefer-no-csd`, plus its own focus ring), so only the client-side rows apply there. This is a KWin-only feature: a gray-list item under `0000` §4.

## Decided: appearance is a normal Plasma setting, not per-session

A zee session doesn't swap the look in and out at login and logout, as it does with Alt+Tab. Swapping appearance would be fragile:
- GTK apps read their settings when they start, so apps that are already running would keep the old look.
- A crash would leave the swapped look in place.
- It would race with System Settings and kde-gtk-config.

zee ships the pieces of a Zed look as a normal KDE appearance (§2). You choose it in System Settings once, and it then applies to normal Plasma and zee sessions alike. KDE's own tools apply it, and kde-gtk-config carries it into GTK apps.

Behavior that only makes sense with zee as the shell goes in zee's KWin script (§1). Only zee sessions load it, and its settings live in its own config section, so normal Plasma never sees them.

## 1. Hide title bars when maximized (zee sessions only) — done (2026-12-15)

Built as described below:
- `plasma/session/zee-kwin.js`, plus `zee-kwin-restore.js` run once by `restore`.
- The helper is now `plasma/session/zee-session-kwin`. The installer removes the old `zee-session-shortcuts` and `zee-shortcuts.js`.
- `tests/ui/session.sh` covers it on nested KWin. `zee-dev-window --decorations server|client` gives test windows a KWin title bar or their own.
- KWin has no hook for a script being unloaded, so `restore` runs `zee-kwin-restore.js`. It gives every fully maximized, borderless window its frame back.


- **Where:** the KWin script that zee sessions load at runtime. Today it's `plasma/session/zee-kwin.js`, loaded by `zee-session-kwin take` and unloaded by `restore`. It grows into zee's KWin extension (`zee-kwin.js`), and the helper script is renamed to match.
- **How:** watch every window's maximize state, and set `window.noBorder` while it's fully maximized. Undo that when it's un-maximized, and for every window when the script is unloaded.
  - Only touch windows that have a KWin title bar (frame taller than the client area), and remember which ones zee changed, so a window made borderless on purpose stays that way.
  - Half-screen tiling keeps its title bar.
- **Setting:** on by default. It's stored in the script's own section of `kwinrc` (`[Script-<plugin id>]`, read with `readConfig`), which only a zee session's KWin reads. That makes it persistent, and normal Plasma never sees it. When zee has a settings UI (`0500`), it writes the same key.
- **Not used:** KWin's global `BorderlessMaximizedWindows` option. It would change normal Plasma too.
- **Test:** `tests/ui/session.sh` on nested KWin, if possible: open a `zee-dev-window`, maximize it through KWin scripting, and check that `noBorder` is set, and cleared again on un-maximize.

## 2. A Zed look for KWin and GTK (after `0001` §1)

Status (2026-12-15): built. The lock screen turned out not to belong here: Plasma 6 keeps it in the *shell* package, not the look-and-feel one, so it ships with the session (`0001` §2), and normal Plasma keeps Breeze's. The Global Theme "Zee" is colors, title bars and icons.
- `themes/` is its own optional package ("toolkit themes"; was `plasma/theme/` and `script/install-plasma-theme` until 2026-12-15, when it gained GTK and stopped being Plasma-only), installed by `script/install-toolkit-themes` into `~/.local/share` and `~/.config` (`--uninstall`, `--dest`). The KDE parts aren't applied: you pick "Zee" in System Settings. The GTK part applies at once (below).
  - `generate` (python3, stdlib only) reads `zee export-theme`'s `tokens.json` and writes `color-schemes/Zee.colors`, `aurorae/themes/zee/` and `plasma/look-and-feel/io.github.paradigmpost.zee/`. Translucent token colors are flattened onto `background`, since neither format has alpha.
  - `aurorae/*.in` are templates (`$name` placeholders); `button.svg.in` becomes one SVG per button, with the glyphs in `generate`.
  - The tokens gained `editorBackground`, for the color scheme's View group (lists, text fields).
- Decoration: a flat bar in `titleBar`/`titleBarInactive`, a 1 px `border` all round with 8 px (`radius.lg`) top corners, centered title, and –/□/✕ glyphs in `iconMuted` with a rounded `ghostElementHover` fill on hover (`error` for close). Maximized: square and borderless (normal Plasma; zee sessions hide the bar, §1).
  - Sizes: a 32 px bar (`TitleHeight`, the panel's height) and 1 px borders. Aurorae clamps the theme's borders to a range set by KWin's border size: 4–6 px at Normal, which is also what "Theme's default" gives an Aurorae theme, and 1–4 px at Tiny (read from Aurorae's source, `KDE/aurorae` `v1/lib/auroraetheme.cpp`; checked on nested KWin: 408×236 at Normal, 402×233 at Tiny, for a 400×200 window). So the Global Theme sets `BorderSizeAuto=false` and `BorderSize=Tiny`. Tradeoff: a 1 px edge is hard to grab for resizing; Alt+right-drag (or Alt+F8) still works.
  - Aurorae's frame slicer sizes the corners from the side elements, so the side elements are as wide as the corner radius even though KWin's border is 1 px.
- Icons "Zee" (`themes/icons/`): GTK apps that draw their own title bar (libadwaita like GNOME Files, GTK3 header bars) take its buttons from the icon theme (`window-{minimize,maximize,restore,close}-symbolic`), not from the KWin decoration. kde-gtk-config's `window_decorations.css` copies of the decoration's buttons are only read by the Breeze GTK theme, which we don't use. So the icon theme has just those four icons, in the decoration's shapes, and inherits Breeze Dark for everything else. The Global Theme selects it.
  - The fallback is fixed at Breeze Dark: someone who uses another icon theme loses it by picking Zee's icons. Fine while this is opt-in.
  - Symbolic icons are fill-only: GTK recolors them by forcing `fill`, which would fill in a stroked outline.
  - libadwaita's round button backgrounds: now replaced by the GTK stylesheets (next bullet).
- **GTK colors and buttons (2026-12-15).** In a real session Dolphin (Qt) had Zed's colors but GNOME Files and Calculator (libadwaita) had libadwaita's grays and round button backgrounds. Why:
  - kde-gtk-config's `colors.css` only defines `*_breeze` names, read only by the Breeze GTK theme (`breeze-gtk`, not installed). GTK 3 apps fell back to the built-in Adwaita; libadwaita ignores GTK themes altogether.
  - libadwaita (1.10) still takes its palette from named colors (`@define-color window_bg_color …`), and loads the user's `~/.config/gtk-4.0/gtk.css` above its own stylesheet. adw-gtk3 (`adw-gtk-theme`), a GTK 3 port of libadwaita's look, reads the same names.
  - So `generate` writes `gtk-3.0/zee.css` and `gtk-4.0/zee.css` (templates in `themes/gtk/`): libadwaita's named colors from the tokens, and window buttons as the decoration draws them (flat, `radius.md` hover square, `error` close) for libadwaita's `windowcontrols` and GTK 3's `button.titlebutton`. The installer adds `@import 'zee.css';` to each `gtk.css`, as kde-gtk-config adds its own imports, keeping the rest of the file; `--uninstall` takes out only that line.
  - GTK has one user stylesheet, so this applies to every session at once, not through the Global Theme, and stays until `--uninstall`.
  - GTK 3 takes the colors with the `adw-gtk3-dark` theme (optional `adw-gtk-theme`); with the built-in Adwaita only the window buttons change.
  - kde-gtk-config's main branch (after 6.8.4, so likely Plasma 6.9) adds the same two things from the KDE color scheme: libadwaita colors (`ColorizeAdwaita` in kdeglobals) and GTK window buttons drawn from the KWin decoration. With both, whichever import comes later in `gtk.css` wins; either way the result is Zee's colors, ours closer to the tokens. Nothing to coordinate.
- Test: `tests/ui/toolkit-themes.sh` generates and installs into the nested session's data dir, selects the decoration, checks KWin loaded it (`supportInformation`) and that windows get a title bar, and screenshots focused and unfocused bars. Then it opens a GTK3 and a libadwaita window (`tests/ui/gtk-window`), checks every window-control icon resolves to Zee's and that zee's GTK colors loaded (`window_bg_color`), and screenshots each. GTK 3 runs on `adw-gtk3-dark` when installed. GTK reads its icon theme through the settings portal, from gsettings, so the test sets those, as kde-gtk-config would.
- The test also checks the exact frame size (482×233 for 480×200), hovers close and maximize and holds minimize down for screenshots, and checks the minimize button minimizes. (With the test's virtual pointer, releasing away from a held button still clicks it, so the test lets it.)
- Screenshots checked 2026-12-15: close hovers red, maximize and minimize get a raised background (pressed a shade lighter than hover), and GTK3 and libadwaita draw Zee's icons. With the GTK stylesheets (same day): both in zee's colors, flat buttons. The pressed shot is taken inside the same zee-dev-input run, which releases the pointer when it exits.
- On logins without Plasma (`0005`), the settings kde-gtk-config carries (icon theme, fonts, cursor, button layout) and Qt's need for `plasma-integration` are `0007-theme-sync.md`.
- Left: in a real session, after `script/install-toolkit-themes`, check GNOME Files and Calculator (libadwaita) and a GTK 3 app with `adw-gtk3-dark` picked.

All of these are generated from the theme-token export (`0001` §1), so they can't drift from zee:
- **A KDE color scheme** (`.colors`). Through kde-gtk-config, GTK apps get its colors too.
- **A KWin decoration.**
  - Start with an **Aurorae theme**: SVG files plus `metadata`/`rc` files, no code. It's enough for colors, button glyphs and sizes. The button layout comes from KWin's decoration settings, and kde-gtk-config carries it to GTK apps (Zen's bar).
  - If Aurorae falls short, write a **KDecoration3 plugin** (C++, like Breeze), which gives full control over shapes and hover states.
- **A Plasma look-and-feel package** bundling them with the lock screen (`0001` §2). You pick it in System Settings → Global Theme.

Per-app notes for the docs:
- Ghostty already uses KWin's bar on KDE.
- Zen and Firefox draw their own unless tabs in the title bar are turned off. Their buttons follow GTK's settings, so the layout matches either way.

## Done when

- §1: in a zee session on KWin, maximized windows with KWin title bars show none, and get them back when un-maximized; normal Plasma is unaffected. The setting persists and can be turned off.
- §2: KWin's title bars use a Zed-styled decoration, and GTK apps' colors and buttons follow it through kde-gtk-config. Installable as one look-and-feel package (the lock screen ships with the session instead, `0001` §2).
