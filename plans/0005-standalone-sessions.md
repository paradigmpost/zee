# 0005 — Sessions without Plasma: "Zee (niri)" and "Zee (KWin)"

Status: **direction decided, not started** (2026-12-15). Reopens `0000` §7's "How much of Plasma to keep: all of it except plasmashell".
Follows: [`0000-gpui-shell.md`](0000-gpui-shell.md). Sets the rules for [`0100-system-tray.md`](0100-system-tray.md) and [`0300-notifications.md`](0300-notifications.md), which come later by number but are partly built already (see "What this means for 0100 and 0300").

## Goal

zee becomes the desktop, not a skin for Plasma. Two logins, both named for what runs under zee:

- **Zee (niri):** niri plus zee. No Plasma at all.
- **Zee (KWin):** KWin plus zee, without Plasma's session: no `startplasma-wayland`, no plasmashell, no ksmserver, no kded running Plasma's modules.

"Plasma (zee)" (today's login, `plasma/session/`) stays while these grow. It either goes away or stays as the easy option for people who want Plasma underneath; decide when Zee (KWin) works.

What "without Plasma" means, precisely: zee doesn't **run** Plasma's session. KDE libraries and standalone KDE programs are fine as dependencies:
- KWin itself links Plasma libraries (`libplasma`, `plasma-activities`) and kscreenlocker (checked: Arch `kwin` 6.8.3).
- The KDE portal and PowerDevil need the `plasma-workspace` package installed (checked: Arch's dependencies), but not Plasma's session running.

## Order

1. **Zee (niri)** first. It forces zee to own most of the pieces Plasma provides today (table below), with no Plasma to fall back on. `niri/session/` with its own installer, next to `plasma/session/` (the tree's package layout).
2. **Zee (KWin)**: reuses what (1) built. What's left is KWin-specific: starting KWin and its own dependencies, which mostly stay (lock screen, portal).
3. Decide the fate of "Plasma (zee)", and rename the logins: today's `Name=` only, keeping `zee-plasma.desktop` so display managers remember the last session.

Packaging (one package per `plasma/…` and `niri/…` folder, discussed 2026-12-15) waits until after (1), since that changes what each package holds.

## Each Plasma piece

From the systemd user units a Plasma 6 login starts (`/usr/lib/systemd/user/plasma-*.service`), plus the parts that aren't units. "Ours" means zee or a zee-owned helper; "standalone" means a KDE program run without Plasma's session.

| Piece (unit) | Today ("Plasma (zee)") | niri | KWin without Plasma |
|---|---|---|---|
| Session start, logout, session restore (`ksmserver`, `plasma-restoresession`, startplasma) | Plasma; zee's power menu logs out through ksmserver (`0001` §5) | Ours (systemd user target); logout and shutdown already fall back to niri/logind when ksmserver isn't there (`power.rs`, 2026-12-15); no session restore | Same as niri, starting KWin instead |
| Shell (`plasmashell`) | **zee** | zee | zee |
| Login splash (`ksplash`) | Plasma; zee ends it (`splash.rs`) | none | none |
| Compositor, global shortcuts | KWin (kglobalaccel is inside it) | niri (its own key bindings) | KWin |
| Lock screen | kscreenlocker, inside KWin; zee's QML theme (`0001` §2) | Ours, GPUI on `ext-session-lock-v1` (needs the GPUI patch, `0000`) | **kscreenlocker stays**: KWin 6.8 has no `ext-session-lock-v1` (checked: not in `libkwin`); locking is built in. zee's QML lock screen (`0001` §2). **Checked 2026-12-15:** the greeter loads it from a Plasma *shell* package named by `PLASMA_DEFAULT_SHELL`, which KWin passes on; the package structure comes from libplasma (a KWin dependency), not plasma-workspace, so it needs no Plasma session. |
| Notifications server | **zee** (`0300`) | zee | zee |
| Volume, and its keys (plasma-pa, inside plasmashell) | **zee** (`wpctl`, `0001` §3); the keys borrowed from plasma-pa's `kmix` shortcuts | zee; niri `binds` calling `zee msg volume-up` etc. | zee; with no `kmix` component, zee's KWin script takes the standard keys |
| Tray-icon watcher (SNI, kded's `statusnotifierwatcher`) | Plasma (kded) | Ours (`0100`) | Ours, same code |
| X11 tray icons (`xembedsniproxy`) | Plasma | Drop, or run it standalone | Same |
| Power: idle → dim/suspend, lid, power buttons, battery actions (`powerdevil`) | Plasma | Ours, or a standalone idle daemon (e.g. `swayidle`); logind for lid and buttons | ⚠ Decide: PowerDevil standalone (needs plasma-workspace installed; check it runs without Plasma's session) or ours, as on niri |
| Brightness, and its keys | PowerDevil; its OSD calls reach zee through Plasma's OSD service, which zee serves (`0001` §3) | Ours (`0100`) | Follows the power decision; with PowerDevil kept, the OSD already works |
| Night Light schedule (`knighttimed`) | Plasma | Ours (`0100`, gamma control) | KWin's Night Light over D-Bus (`0100`); `knighttime` is standalone (checked), so keep it |
| Polkit agent (`polkit-agent`) | Plasma | `polkit-kde-agent` standalone (checked: no Plasma dependency), later ours in GPUI (`0100` §2.6, LUKS) | Same |
| Portals (`xdg-desktop-portal-kde`) | Plasma | niri's usual set (`xdg-desktop-portal-gnome` for screen casting, `-gtk` for the rest) | **Keep the KDE portal standalone**: screen sharing on KWin goes through it |
| Wi-Fi passwords (NetworkManager secret agent, in kded / plasma-nm) | Plasma | Ours (`0200`) | Ours |
| GTK settings sync (kded's `kde-gtk-config`) | Plasma: carries icon theme, fonts and button layout to GTK; colors and window buttons come from zee's GTK stylesheets (`themes/`, `0003` §2), which need no Plasma | Ours: zee writes the gsettings and `settings.ini` from its own settings; the stylesheets as on Plasma | Ours, same code; or run kded standalone (checked: `kded` and `kde-gtk-config` have no Plasma dependency) |
| App launcher (`krunner`) | zee's launcher; KRunner still installed | zee | zee |
| Display layout | KWin (stores it itself in Plasma 6); System Settings to change it | niri's config; `0100` §2.7 | KWin; ⚠ a way to change it without System Settings (`0500`) |
| Keyboard layout, accessibility (`kaccess`), activities (`kactivitymanagerd`), system stats, global menu, startup sound, KRunner's file search | Plasma | Drop unless something needs them | Same; `plasma-activities` stays a library for KWin |
| Settings UI | System Settings | zee's settings (`0500`) | zee's settings; System Settings (standalone, checked) for what zee doesn't cover yet |
| Picking the look | System Settings → Global Theme (`themes/`) | zee's theme setting, written to GTK and Qt (`kdeglobals`) directly | Same as niri; the Aurorae decoration and color scheme still apply, since KWin and Qt apps read them without Plasma |

## What this means for 0100 and 0300

They're numbered after this plan but were written first, assuming Plasma stays under KWin (`0000` §7). From now on:

- **`0100`:** build each tray piece so it works with no Plasma underneath; on "Plasma (zee)" it may defer to Plasma's version (and must, where two can't run at once: Klipper vs clipboard history, PowerDevil vs our brightness). `0100` §4's "Session decision" bullet is answered by the table above. The SNI watcher is needed on both new logins, so it's no longer "niri only".
- **`0300`:** zee is the notifications server on every login. The "only when it replaces plasmashell" condition only matters for "Plasma (zee)". Notifications from Plasma's own services (PowerDevil, kded) go away with them on the new logins; their replacements send through zee.
- **`0003` §2:** the theme package keeps working without Plasma except for two things: the Global Theme package (a Plasma feature) and kde-gtk-config's sync. zee's theme setting replaces both on the new logins.
- **`0001`:** the niri lock screen is already planned as GPUI; the KWin one stays a QML theme, as decided there.

## Done when

- **Zee (niri):** a real login with zee, no Plasma processes running; tray icons, notifications, lock, idle/suspend, polkit prompts, screen sharing and GTK theming all work.
- **Zee (KWin):** the same on KWin, with only KWin's own dependencies from KDE running (kscreenlocker inside KWin, the KDE portal, and whatever the power decision keeps).
- "Plasma (zee)" kept or retired, logins renamed.
