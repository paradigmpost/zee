# 0300 — Notifications

Status: **core done (2026-12-15)**: `crates/shell/src/notifications.rs`, `tests/ui/notifications.sh`. Left: see "Not yet" below.

## Done

- Server: `Notify`, `CloseNotification`, `GetCapabilities` (`body`, `body-markup`, `actions`, `icon-static`), `GetServerInformation`; `ActionInvoked` and `NotificationClosed`, sent in order from one thread (apps stop listening at the close). zee requests the name with `DoNotQueue` and serves only if it's free: in a normal Plasma session plasmashell keeps it.
- Cards: a top-right overlay (layer surface, `FitToContent`) on the focused output, newest on top, at most 5 shown. App icon (`app_icon`, the `image-path` hint, else `desktop-entry`/app name via `AppIcons`), app name, summary, body (markup stripped, entities decoded, 400 chars), action buttons, close button. Clicking a card runs its `default` action, else dismisses it; `resident` notifications stay after an action. `replaces_id` updates in place.
- Timeouts: as sent; `-1` → 5 s (low) / 8 s (normal); critical never expires. Hovering pauses (2 s grace after).
- `zee msg notifications-clear` dismisses all (bindable).

## Not yet

- History, unread badge, Do Not Disturb (with the tray, `0100` §1). Persisting history.
- `ActivationToken` before `ActionInvoked` (XDG activation, so the app may raise its window; KWin may refuse focus without it).
- `image-data` hints (raw pixels), sounds (`sound-file`/`sound-name`), `x-kde-urls` previews, inline replies, KDE job progress (`org.kde.JobViewServer`, file copies in Dolphin).
- Which output: today the compositor's focused one when the stack opens; it stays there until the stack empties.
Related: `0100-system-tray.md` §1 (history list, unread badge, Do Not Disturb in the tray), §4 (shared service state).

## What

- **Daemon:** zee owns `org.freedesktop.Notifications` on the session bus (zbus, like `commands.rs`):
  - `Notify`, `CloseNotification`, `GetCapabilities`, `GetServerInformation`
  - signals `NotificationClosed`, `ActionInvoked`, `ActivationToken`
  - capabilities: body, body-markup (a safe subset), actions, icon-static, persistence
- **Popups:** a layer-shell overlay stack in the corner of the output with the focused window (or the primary output). Zed-styled cards with an app icon, summary, body, action buttons and a close button. Hovering pauses the timeout. Urgency maps to default timeouts; critical notifications stay until dismissed.
- **History:** kept in memory (persisted later), grouped by app, shown in a tray popover (0100). Unread badge on the tray item.
- **Do Not Disturb:** a toggle that suppresses popups but still records history. Critical notifications still show.

## Session interplay

- Only one server can own the bus name. In a Plasma session, `plasmashell` owns it, so zee takes it only when it replaces plasmashell (0000 Phase 1, session integration). On `0005`'s logins without Plasma zee is always the server, and replaces the notifications Plasma's own services used to send. Under niri, no other daemon (mako, dunst, swaync) may run alongside zee.
- KDE apps that use KNotification go through the same spec, so nothing KDE-specific is needed.

## Testing

- Nested sessions have their own D-Bus bus, so tests can send notifications with `notify-send` (libnotify) or `gdbus call` and assert on stable log lines (`notification: id=… app=… summary=…`, `notification closed: id=… reason=…`), plus screenshots.

## Open questions

- Inline replies (KDE's `x-kde-reply-*` hints)? Not at first.
- Images in the body / `image-data` hints: needs GPUI image loading from raw pixel data; check what GPUI offers.
