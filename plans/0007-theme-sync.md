# 0007 — Theme sync: zee's look in other apps, on every login

Status: **partly done** (2026-12-15). Split out of `0005`'s "GTK settings sync" and "Picking the look" rows. Needed for "Zee (niri)" and "Zee (KWin)" (`0005`), which run neither Plasma's Global Theme nor kde-gtk-config.
Follows: [`0003-title-bars.md`](0003-title-bars.md) §2 (the toolkit themes). Feeds: [`0500-settings.md`](0500-settings.md) (a theme setting picks what gets synced).

## Goal

Apps zee doesn't draw (GTK 3, GTK 4/libadwaita, Qt/KDE) look like zee on every login, without Plasma's session. Today, on "Plasma (zee)", two Plasma pieces do part of this: the Global Theme (picked in System Settings) and kde-gtk-config (a kded module that copies Plasma's settings to GTK). Neither runs on the new logins.

## Done

- **Toolkit themes** (`themes/`, `script/install-toolkit-themes`, `0003` §2), generated from zee's tokens:
  - **GTK colors and window buttons:** `~/.config/gtk-{3,4}.0/zee.css`, imported from `gtk.css`. Applies in every session, with or without kde-gtk-config. GTK 3 takes the colors on the `adw-gtk3-dark` theme (optional `adw-gtk-theme`).
  - **Icons "Zee":** GTK's window-control icons, Breeze Dark for the rest.
  - **Color scheme "Zee"** (Qt/KDE apps), **KWin decoration** (Aurorae), and **Plasma Global Theme** "Zee" selecting those three.
- On "Plasma (zee)" and normal Plasma, kde-gtk-config carries the rest (icon theme, fonts, cursor, button layout) once Zee is picked in System Settings.

## Left

What kde-gtk-config and the Global Theme do on Plasma, done by zee on the new logins. On "Plasma (zee)" zee leaves these alone: kde-gtk-config owns them there, and two writers would fight.

1. **GTK settings**, written to both places GTK reads, the way kde-gtk-config writes them:
   - gsettings `org.gnome.desktop.interface`: `icon-theme` (Zee), `gtk-theme` (`adw-gtk3-dark` when installed), `color-scheme` (`prefer-dark`), `font-name`, `monospace-font-name`, `cursor-theme`, `cursor-size`; `org.gnome.desktop.wm.preferences` `button-layout`. GTK 4 reads these through the settings portal; GTK 3 through it or `settings.ini`.
   - `~/.config/gtk-{3,4}.0/settings.ini`: the same keys (`gtk-icon-theme-name`, `gtk-theme-name`, `gtk-application-prefer-dark-theme`, `gtk-font-name`, `gtk-cursor-theme-name`, `gtk-cursor-theme-size`, `gtk-decoration-layout`), for apps without the portal.
   - ⚠ Which portal serves the settings on each login decides what GTK 4 sees: on niri, `xdg-desktop-portal-gnome` or `-gtk` read gsettings; on KWin without Plasma, the KDE portal reads `kdeglobals` (item 2). Check each.
2. **Qt and KDE apps:**
   - `plasma-integration` (optional package), selected with `QT_QPA_PLATFORMTHEME=kde` in the session's environment: the Qt platform theme that makes Qt apps read `kdeglobals` (color scheme, icons, fonts, widget style) outside Plasma.
   - `kdeglobals`: the color scheme applied (`plasma-apply-colorscheme Zee`, standalone in plasma-workspace, copies the scheme's colors in), `[Icons] Theme=Zee`, fonts, `[KDE] widgetStyle=Breeze` (package `breeze`).
3. **Cursor:** `XCURSOR_THEME` and `XCURSOR_SIZE` in the session's environment, niri's `cursor` section, and the gsettings keys above. Theme: Breeze's (`breeze_cursors`) to start.
4. **Who writes, and when:** these are per-user files that every login shares (as on Plasma, `0003` "Decided"), so writing them changes normal Plasma's GTK and Qt settings too. Options: the login's session script at start, or zee on startup when it isn't on "Plasma (zee)". Decide when building; the session script is simpler and keeps zee out of it.
5. **Light and dark:** the portal's `org.freedesktop.appearance color-scheme`, together with `0100` §2.4's theme switch.
6. **Tests:** a nested-session check that a GTK 3, a libadwaita and a Qt window pick up the icon theme, fonts and colors with only zee's writer running (no kde-gtk-config).

## Later

- **Login screen:** the display manager is shared by every login (SDDM here). An SDDM theme in zee's look could reuse the lock screen's QML (`0001` §2) and tokens, as part of the toolkit themes.
- zee's theme setting (`0500`) as the single source: changing it regenerates the toolkit themes and rewrites the settings above.

## Done when

- On "Zee (niri)" and "Zee (KWin)", GTK 3, libadwaita and Qt apps show zee's colors, icons, fonts and cursor with no Plasma process running, and `tests/ui/` checks it.
