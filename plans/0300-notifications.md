# 0300 — Notifications

Status: **planned with `0001` (formerly 0000 Phase 4).** Split out of Phase 2 on 2026-12-15; it has nothing to do with the launcher.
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

- Only one server can own the bus name. In a Plasma session, `plasmashell` owns it, so zee takes it only when it replaces plasmashell (0000 Phase 1, session integration). Under niri, no other daemon (mako, dunst, swaync) may run alongside zee.
- KDE apps that use KNotification go through the same spec, so nothing KDE-specific is needed.

## Testing

- Nested sessions have their own D-Bus bus, so tests can send notifications with `notify-send` (libnotify) or `gdbus call` and assert on stable log lines (`notification: id=… app=… summary=…`, `notification closed: id=… reason=…`), plus screenshots.

## Open questions

- Inline replies (KDE's `x-kde-reply-*` hints)? Not at first.
- Images in the body / `image-data` hints: needs GPUI image loading from raw pixel data; check what GPUI offers.
