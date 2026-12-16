# 0007 — Theme sync: zee's look in other apps, on every login

Status: **partly done** (2026-12-15; the "Zee (niri)" session's KDE/Qt environment 2026-12-16). Split out of `0005`'s "GTK settings sync" and "Picking the look" rows. Needed for "Zee (niri)" and "Zee (KWin)" (`0005`), which run neither Plasma's Global Theme nor kde-gtk-config.
Follows: [`0003-title-bars.md`](0003-title-bars.md) §2 (the toolkit themes). Feeds: [`0500-settings.md`](0500-settings.md) (a theme setting picks what gets synced).

## Goal

Apps zee doesn't draw (GTK 3, GTK 4/libadwaita, Qt/KDE) look like zee on every login, without Plasma's session. Today, on "Plasma (zee)", two Plasma pieces do part of this: the Global Theme (picked in System Settings) and kde-gtk-config (a kded module that copies Plasma's settings to GTK). Neither runs on the new logins.

## Done

- **Toolkit themes** (`themes/`, `script/install-toolkit-themes`, `0003` §2), generated from zee's tokens:
  - **GTK colors and window buttons:** `~/.config/gtk-{3,4}.0/zee.css`, imported from `gtk.css`. Applies in every session, with or without kde-gtk-config. GTK 3 takes the colors on the `adw-gtk3-dark` theme (optional `adw-gtk-theme`).
  - **Icons "Zee":** GTK's window-control icons, Breeze Dark for the rest.
  - **Color scheme "Zee"** (Qt/KDE apps), **KWin decoration** (Aurorae), and **Plasma Global Theme** "Zee" selecting those three.
- On "Plasma (zee)" and normal Plasma, kde-gtk-config carries the rest (icon theme, fonts, cursor, button layout) once Zee is picked in System Settings.
- **"Zee (niri)" session environment** (`niri/session/zee-niri-session`, 2026-12-16), as Plasma's startup sets it; ⚠ check on the next real login:
  - `XDG_CONFIG_DIRS` starts with `~/.config/kdedefaults`, where applying a Global Theme writes its choices (`kdeglobals` `[General] ColorScheme=Zee`, …). Without it KDE programs on niri saw no color scheme and fell back to Breeze's light default (checked with `kreadconfig6`), so KDE's portal told apps "light" while Plasma's own setting is dark.
  - `QT_QPA_PLATFORMTHEME=kde` (`plasma-integration`): Qt apps follow `kdeglobals` (item 2).

## Where things stand on this machine (2026-12-16, first real "Zee (niri)" login)

- **GTK settings are already dark** with nothing of zee's running: gsettings `color-scheme` `prefer-dark`, `gtk-theme` `adw-gtk3-dark`, `icon-theme` Zee. kde-gtk-config wrote them on Plasma, and gsettings are per user, so every login keeps them until something changes them. A fresh user on "Zee (niri)" alone gets none of this: item 1 is still needed.
- **Which portal answers "light or dark" (`org.freedesktop.appearance color-scheme`):** niri's `niri-portals.conf` picks GNOME's and GTK's portals, which read gsettings and answer dark. But a user `~/.config/xdg-desktop-portal/portals.conf` beats every desktop's file in `/usr/share`, and this machine's (the user's own, from before zee) sends everything to KDE's portal, which answered light until the environment fix above. It also sends screen sharing to KDE's portal, which only works on KWin.
  - Proposed, not built: the session's `XDG_CURRENT_DESKTOP` becomes `zee:niri`, and the installer writes `~/.config/xdg-desktop-portal/zee-portals.conf`. In each directory the portal tries `<desktop>-portals.conf` for every name in `XDG_CURRENT_DESKTOP` before `portals.conf` (`portals.conf(5)`, 1.22), so zee's file wins on "Zee (niri)" only, and a user's `portals.conf` keeps applying elsewhere. Contents: niri's choices (GNOME, GTK; GNOME for screen casting). ⚠ Check that niri keeps an `XDG_CURRENT_DESKTOP` it's given, and what `zee:` in it does to apps (`OnlyShowIn=`/`NotShowIn=` match any listed name, so apps for niri still show).

## Left

What kde-gtk-config and the Global Theme do on Plasma, done by zee on the new logins. On "Plasma (zee)" zee leaves these alone: kde-gtk-config owns them there, and two writers would fight.

1. **GTK settings**, written to both places GTK reads, the way kde-gtk-config writes them:
   - gsettings `org.gnome.desktop.interface`: `icon-theme` (Zee), `gtk-theme` (`adw-gtk3-dark` when installed), `color-scheme` (`prefer-dark`), `font-name`, `monospace-font-name`, `cursor-theme`, `cursor-size`; `org.gnome.desktop.wm.preferences` `button-layout`. GTK 4 reads these through the settings portal; GTK 3 through it or `settings.ini`.
   - `~/.config/gtk-{3,4}.0/settings.ini`: the same keys (`gtk-icon-theme-name`, `gtk-theme-name`, `gtk-application-prefer-dark-theme`, `gtk-font-name`, `gtk-cursor-theme-name`, `gtk-cursor-theme-size`, `gtk-decoration-layout`), for apps without the portal.
   - Which portal serves the settings on each login decides what GTK 4 sees: on niri, `xdg-desktop-portal-gnome` or `-gtk` read gsettings, unless a user `portals.conf` picks another (above); on KWin without Plasma, the KDE portal reads `kdeglobals` (item 2), which needs `kdedefaults` on the path.
2. **Qt and KDE apps:**
   - `plasma-integration` (optional package), selected with `QT_QPA_PLATFORMTHEME=kde` in the session's environment: the Qt platform theme that makes Qt apps read `kdeglobals` (color scheme, icons, fonts, widget style) outside Plasma. Set on "Zee (niri)" (Done, above); "Zee (KWin)" needs the same.
   - `kdeglobals`: the color scheme applied (`plasma-apply-colorscheme Zee`, standalone in plasma-workspace, copies the scheme's colors in), `[Icons] Theme=Zee`, fonts, `[KDE] widgetStyle=Breeze` (package `breeze`).
3. **Cursor:** `XCURSOR_THEME` and `XCURSOR_SIZE` in the session's environment, niri's `cursor` section, and the gsettings keys above. Theme: Breeze's (`breeze_cursors`) to start.
4. **Who writes, and when:** these are per-user files that every login shares (as on Plasma, `0003` "Decided"), so writing them changes normal Plasma's GTK and Qt settings too. Options: the login's session script at start, or zee on startup when it isn't on "Plasma (zee)". Decide when building; the session script is simpler and keeps zee out of it.
5. **Light and dark:** the portal's `org.freedesktop.appearance color-scheme`, together with `0100` §2.4's theme switch. Today it follows what Plasma last applied (gsettings and `kdedefaults`, above); zee doesn't choose it yet.
6. **Login screen: an SDDM theme in zee's look** (decided 2026-12-15). The display manager is shared by every login; this machine runs SDDM 0.21, with its Qt 6 greeter (`sddm-greeter-qt6`).
   - A QML theme reusing the lock screen's pieces (`plasma/session/shell/contents/lockscreen/`) and its exported tokens: clock, date, a card with the user, password and a **session picker** (it's where you choose Zee (niri), Zee (KWin), Plasma…), plus power buttons. SDDM's own API (`sddm.login()`, `userModel`, `sessionModel`) instead of kscreenlocker's.
   - No wallpaper of the user's before login: a plain background in `background`, or a fixed image shipped with the theme.
   - Part of the toolkit themes, but it needs root: the theme goes in `/usr/share/sddm/themes/zee/` (the `sddm` user reads it), selected by `/etc/sddm.conf.d/zee.conf` (`[Theme] Current=zee`). The installer prints the `sudo` commands. Today's is Breeze's (`plasma-desktop`).
   - Tests: `sddm-greeter-qt6 --test-mode --theme DIR` runs a theme as an ordinary window, so it can run in nested KWin and niri like the lock-screen preview (no real login is attempted in test mode).
7. **Tests:** a nested-session check that a GTK 3, a libadwaita and a Qt window pick up the icon theme, fonts and colors with only zee's writer running (no kde-gtk-config).

## Later

- zee's theme setting (`0500`) as the single source: changing it regenerates the toolkit themes and rewrites the settings above.

## Done when

- On "Zee (niri)" and "Zee (KWin)", GTK 3, libadwaita and Qt apps show zee's colors, icons, fonts and cursor with no Plasma process running, and `tests/ui/` checks it.
- SDDM shows zee's login screen, with a session picker, checked in test mode by `tests/ui/`.
