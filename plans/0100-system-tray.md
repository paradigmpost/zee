# 0100 — System tray & quick settings

Status: **later**. This isn't Phase 1 work, but Phase 0 and Phase 1 must not rule any of it out (see §4).
Written: 2026-12-14
Follows: [`0000-gpui-shell.md`](0000-gpui-shell.md)

## 1. Goal

Everything in today's Plasma system tray carries over. That covers the KDE built-in applets, which we reimplement, and third-party tray icons, which we host.

| # | Item | What it replaces | Kind |
|---|---|---|---|
| 1 | Notifications | Plasma notification applet + popups | built-in |
| 2 | Clipboard history | Klipper | built-in |
| 3 | Sound | Plasma audio volume applet (plasma-pa) | built-in |
| 4 | Brightness & color | "Brightness and Color" applet: brightness, Night Light, theme switch | built-in |
| 5 | Easy Effects | quick access (bypass, presets, open) | third-party app, custom applet |
| 6 | Disks & devices | Device notifier | built-in |
| 7 | Display configuration | Quick link to display settings | built-in |
| 8 | Power management | Power profile + "block sleep" (from the battery/power applet) | built-in |
| 9 | Discord, Mullvad, … | Third-party StatusNotifierItem icons | hosted |

Out of scope here: network, Bluetooth, battery and media (MPRIS) aren't in use on this machine. They're planned separately in [`0200-extra-tray-applets.md`](0200-extra-tray-applets.md).

## 2. Per-item notes

Legend: 🟢 portable (shared D-Bus or shared protocol) · 🟡 needs a per-compositor capability (must be flagged per 0000 §4) · ⚠ verify before relying on it.

### 2.1 Notifications 🟢
- We become the `org.freedesktop.Notifications` server. This is its own plan: `0300-notifications.md` (`0001`). The tray part is the history list, the unread badge and a **Do Not Disturb** toggle.
- Support actions, inline reply (KDE extension `x-kde-reply-*` hints; ⚠ check whether Discord uses them), images (`image-data` hint is raw ARGB, so it needs a GPUI image-from-pixels path), urgency, `transient`, `resident`.
- DND should also respect inhibitions from `org.freedesktop.Notifications.Inhibit` (KDE extension) / portal, so fullscreen video and screen sharing silence popups.
- Only one process can own the name. If we keep part of Plasma, make sure `plasmashell` (which owns it today) isn't running.

### 2.2 Clipboard history 🟢 ⚠
- Needs a privileged clipboard protocol so we can watch the clipboard without focus: `ext-data-control-v1` (newer, standardised) or `zwlr_data_control_manager_v1`.
- ⚠ Verify which one KWin exposes to a third-party client (Klipper uses it, but KWin may restrict it to declared clients through the desktop-file `X-KDE-Wayland-Interfaces` mechanism, the same question as 0000 §3.3). niri supports data-control.
- Features: history list with fuzzy search (reuse the launcher's picker), pin items, images, clear, and "don't record" for password managers (`x-kde-passwordManagerHint` MIME type).
- Picking an item sets the clipboard. It doesn't paste into the target app, since that needs input injection, which isn't portable. That's acceptable.
- Store on disk under `$XDG_DATA_HOME/<app>/clipboard/`, with a size limit.

### 2.3 Sound 🟢
- PipeWire. Either `pipewire-rs` (native, best fidelity) or libpulse via `pipewire-pulse` (simpler, well-trodden). Decide when we get there. Lean toward the native API.
- Output/input device picker, master volume and mute, per-application streams, mic mute. The volume OSD (`0001`) shares this service.

### 2.4 Brightness & color
- **Screen brightness 🟢.** ⚠ Superseded by `0005` (2026-12-15): PowerDevil handles brightness and its keys on every login; this applet only shows a slider over its `org.kde.ScreenBrightness` API. The notes below are for if zee ever does it itself. Internal panel: write through logind `org.freedesktop.login1.Session.SetBrightness` (no root needed), and read `/sys/class/backlight`. External monitors: DDC/CI (`ddcutil` / `libddcutil`), which is slow, so debounce it. Keyboard backlight: UPower `KbdBacklight`.
  - On KDE, PowerDevil also manages brightness (`org.kde.ScreenBrightness`). If PowerDevil stays in the session, either use its D-Bus API inside the KWin backend or make sure we don't fight it.
  - KWin 6.8 also advertises `kde_external_brightness_v1` (seen in Phase 0). It lets a client report external-monitor brightness to KWin, which applies it as part of its color pipeline (PowerDevil drives DDC/CI through it). ⚠ Read the protocol before choosing between it and direct DDC/CI on KWin. It's KWin-only, so it lives in `KwinBackend` behind the brightness capability.
- **Night light ✅ (built 2026-12-15; Sam decided it's a required backend feature, not optional).**
  - Every backend reports `NightLight { available, on, active, temperature, target_temperature }` and takes `Request::SetNightLight`. "Unavailable" is a runtime state, not a missing capability.
  - **KWin** (`backend-kwin/src/night_light.rs`) reads `org.kde.KWin.NightLight` properties and follows `PropertiesChanged`. On/off writes `kwinrc` `NightColor/Active` with `kwriteconfig6 --notify`, as System Settings does. That's persistent. It doesn't use `inhibit()`, which only suspends and ends when zee exits. KWin keeps its own schedule and temperatures. Tested on nested KWin (`tests/ui/night-light.sh`).
  - **niri** (`backend-niri/src/gamma.rs`) drives `wlr-gamma-control` itself: one gamma control per output with a 4500 K ramp while on, released when off. This is a manual toggle with no schedule yet. The ramp math is unit-tested. ⚠ **Not yet run against a real niri.** Nested niri has no gamma control (the test checks that it reads as unavailable), so this needs a niri session on a TTY.
  - "Suspend until tomorrow" (KWin `inhibit`) and a niri schedule (sunset/sunrise or fixed times) are follow-ups.
  - **Gamma control, as checked in Phase 0** (2026-12-14, globals advertised to an ordinary client; see 0000 §3.3):

    | | `zwlr_gamma_control_manager_v1` | Built-in night light |
    |---|---|---|
    | KWin 6.8.3 (live session) | ❌ not advertised | ✅ Night Light, `org.kde.KWin.NightLight` D-Bus |
    | niri 26.04 (nested, winit backend) | ❌ not advertised | ❌ |
    | niri on a TTY (DRM backend) | ⚠ untested; expected ✅ | ❌ |

  - KWin: use Night Light over D-Bus. Gamma tools (`wlsunset`, `gammastep`) can't work on KWin, and we must not try. KWin's color management (`wp_color_manager_v1`, ICC profiles, HDR) also owns the output pipeline, which is another reason to leave color to KWin.
  - niri: no built-in night light. The plan is `wlr-gamma-control` driven by us (or by `wlsunset`/`gammastep`). ⚠ The nested run didn't advertise gamma control, which is expected: a winit window can't set the host's gamma ramps. **Before building this, check a real niri session on a TTY.** If niri doesn't offer it there either, night light on niri isn't possible from the shell, and the capability is simply absent.
  - So this is a `NightLight` **optional capability** on the compositor backend, with a different implementation on each side, or none. Same UI wherever it exists: on/off, temperature, schedule. Hide the toggle when the capability is missing.
  - Testing: nested compositors can't exercise either path (no gamma, and the nested KWin's Night Light only affects its own window). Night Light needs a real session.
- **Theme switcher 🟢 (mostly).**
  - The shell's own theme: switch the Zed theme (light/dark pair).
  - Apps (see `0007` §5): set the `org.freedesktop.appearance color-scheme` setting that the portal serves. How we set it depends on which portal backend runs: on KDE it reads `kdeglobals` (`plasma-apply-colorscheme`), and on GTK/GNOME portals it reads the gsettings `color-scheme`. Which portal runs on each login: `0005`.
  - Optional: drive Qt/GTK themes and the KWin decoration theme on KWin. That's KWin-only, so it goes behind a capability.

### 2.5 Easy Effects 🟢 ⚠
- Easy Effects may show its own SNI icon. If so, it falls under §2.9. The custom applet adds the quick actions.
- Quick actions: global bypass toggle, preset picker (output/input), "open Easy Effects".
- ⚠ Verify the control interface of the version installed: the CLI (`easyeffects -l <preset>`, `-b 1|2`, `-p` for presets), possibly a D-Bus or GApplication action, and where presets live (`~/.config/easyeffects/` vs `~/.local/share/easyeffects/`). Recent versions moved from GTK to Qt, so don't trust older docs.

### 2.6 Disks & devices 🟢
- UDisks2 over D-Bus: list removable/hot-plugged drives, mount, unmount, eject or power-off, free-space bar. Open in the file manager via `org.freedesktop.FileManager1` or `xdg-open`.
- Popup notification on insert ("Device connected").
- Phones (MTP) and network mounts come through KIO/Solid in Plasma and aren't covered by UDisks2. Out of scope unless you rely on them.
- Unlocking LUKS needs a passphrase prompt. That's a polkit/udisks flow, so it also depends on which polkit agent runs (`0005`: `polkit-kde-agent` standalone, later ours).

### 2.7 Display configuration 🟡 (trivial)
- The core feature is a quick link that opens the display settings tool. The command depends on the backend: `kcmshell6 kcm_kscreen` on KWin; on niri, something like `wdisplays` (niri supports `wlr-output-management`) or open the niri config.
- Expose it as a backend-provided "open display settings" command, overridable in config.
- Plasma's applet also has a **presentation mode**, which blocks sleep and notifications. That's just §2.8 inhibit + §2.1 DND together, so offer it as one toggle.

### 2.8 Power management 🟢 ⚠
- **Power profile:** power-profiles-daemon over D-Bus (`org.freedesktop.UPower.PowerProfiles`, older name `net.hadess.PowerProfiles`). Show the active profile, list the choices, and show the "degraded" reason.
- **Block sleep quickly:** a toggle that holds:
  1. a logind inhibitor (`org.freedesktop.login1.Manager.Inhibit("sleep:idle", …)`, held by keeping the fd open), and
  2. on KWin with PowerDevil, also `org.freedesktop.PowerManagement.Inhibit` (⚠ verify which one PowerDevil honors for its idle → dim/suspend timer), and/or
  3. a `zwp_idle_inhibit_manager_v1` inhibitor on one of our own surfaces. That's portable, but ⚠ verify that both compositors honor it on a **layer-shell** surface, since some only honor it on visible toplevels.
- On niri, idle → lock/suspend is usually `swayidle`/`hypridle` (via `ext-idle-notify-v1`). They honor (1) and (3), not (2). Decided in `0005` (2026-12-15): PowerDevil runs on niri too, so (2) applies there as well.
- Show who else is inhibiting (logind `ListInhibitors`), like Plasma does.
- Battery % / time remaining: not here; see `0200-extra-tray-applets.md`.

### 2.9 Third-party tray icons (Discord, Mullvad, …) 🟢
- Modern Linux tray = **StatusNotifierItem (SNI)** over D-Bus, with menus over **`com.canonical.dbusmenu`**. libappindicator / Ayatana is just a client library for this. Discord and the Mullvad VPN app are both Electron, and Electron's Linux tray speaks SNI + dbusmenu. ⚠ Confirm each one by watching the bus (`busctl --user monitor`) while it starts.
- We implement:
  - **StatusNotifierHost** (always), and
  - **StatusNotifierWatcher** (`org.kde.StatusNotifierWatcher`) when no one else provides it. In Plasma, kded provides it. On niri, and on `0005`'s KWin login without Plasma, nothing does, so the shell must be able to.
  - Item properties: `IconName` (+ `IconThemePath`) or `IconPixmap` (ARGB32, network byte order), `AttentionIcon*`, `OverlayIcon*`, `Status` (Passive/Active/NeedsAttention), `ToolTip`, `Title`, `ItemIsMenu`.
  - Methods: `Activate` (left click), `SecondaryActivate` (middle click), `ContextMenu` (when there's no dbusmenu), `Scroll`.
  - dbusmenu: fetch the layout, render it with Zed's `ContextMenu`, handle `LayoutUpdated` / `ItemsPropertiesUpdated`, send `Event("clicked")`, `AboutToShow`. Support check/radio items, separators, submenus, icons, disabled items.
- Legacy XEmbed tray icons (old X11 apps): not possible natively on Wayland. Plasma uses `xembedsniproxy` to convert them to SNI, and we can run it too. Only needed if something you use still requires it.

## 3. Shared building blocks (design these once)

1. **`SystemServices` layer, separate from `CompositorBackend`** (now 0000 §3.5). Most of the above is D-Bus and compositor-agnostic. Keep it out of the backend trait. Only Night Light, display settings, theme application and the KWin-specific inhibit path go through backend **capabilities**.
2. **One D-Bus stack** (now 0000 §3.5). Use `zbus` across the whole shell (Notifications server, SNI watcher/host, UDisks2, UPower, PPD, logind, KWin interfaces). Decide in Phase 1 how its async runtime feeds into GPUI's executor (likely: zbus on its own thread or executor, with channels into GPUI entities).
3. **Panel popover infrastructure** (now 0000 §3.6). Every tray item opens a popover anchored to its panel icon. Needs:
   - a layer-shell surface (or `xdg_popup` parented to the panel's layer surface, ⚠ if GPUI supports that) positioned under the icon on the correct output;
   - dismiss on outside click and Esc. Layer-shell has no pointer grab, so the usual trick is a full-output transparent catcher surface or an `xdg_popup` grab;
   - `OnDemand` keyboard focus.
   **Prove this in Phase 0/1.** The quick-settings menu in Phase 1 needs it anyway.
4. **Icons beyond Zed's UI set.** Tray and app icons need a **freedesktop icon-theme lookup** (`IconName` + theme + size + scale, SVG and PNG) and **raw ARGB pixmap → GPUI image**. This is separate from the Zed `IconName` question in 0000 §3.1, but the Phase 0 icon decision should leave room for it. **The theme lookup exists** (`crates/shell/src/app_icons.rs`, used by the launcher, window list and Alt-Tab); raw pixmaps are still to do.
5. **Shared OSD + service state.** The volume and brightness OSDs (`0001`) read the same service entities as the tray popovers. Don't build the OSDs with private state.
6. **Config.** Ordering and visibility of tray items (shown / hidden-in-overflow / disabled), per item, like Plasma's "Entries" settings.

## 4. What the initial build must keep in mind

- Phase 1's panel has a **tray area made of pluggable items**: built-in applets and SNI items render through the same item interface (icon + optional badge + click/scroll handlers + popover). Don't hard-code a clock-and-icons bar.
  - **Done (2026-12-15):** `TrayItem` in `crates/shell/src/tray.rs`. Items are app-wide entities in a `Tray` global, so state is shared across outputs; each panel renders them all and opens an item's popover on its own output (`popover::open`, sized to content). The interface is an id, an icon and a popover for now. Add badges, scrolling and act-on-click when the first item needs them (notifications, volume, SNI). Tooltips need their own popup: GPUI draws them inside the 32 px panel window, which would clip them.
- Build the popover mechanism from §3.3 for the Phase 1 quick-settings menu, so it's already there for the tray later.
- Pick `zbus` from the first D-Bus use onward.
- Session decision: answered by `0005` (2026-12-15), which plans logins without Plasma. Build each piece to work with no Plasma underneath; on "Plasma (zee)" defer to Plasma's version where both can't run at once. Originally: note for each piece whether it comes from Plasma or from us. That covers the SNI watcher (kded), PowerDevil (brightness, idle, inhibit), polkit agent, portal backend (theme), and Klipper (must **not** run alongside our clipboard history).
- ~~Night Light and display settings are the first real users of **optional backend capabilities**.~~ Night Light ended up required on every backend (above). Keep adding features as required for as long as that makes sense, and introduce optional capabilities only when a backend truly can't provide one.

## 5. Suggested ordering (when we get here)

1. SNI host + watcher + dbusmenu (Discord, Mullvad). This exercises popover, menu and icon infrastructure.
2. Sound, power profile + block sleep (small D-Bus clients, high daily use).
3. Notifications history/DND (on top of the `0300-notifications.md` daemon).
4. Brightness + Night Light + theme switch.
5. Disks & devices, display-settings link, Easy Effects.
6. Clipboard history (needs the data-control verification first).
