# 0400 — KWin's own Alt-Tab switcher, themed in QML

Status: **unaccepted.** This is a recorded alternative, not a decision to build it. zee's GPUI switcher (0000 Phase 2) is the Alt-Tab on both KWin and niri, and gets dogfooded daily. Revisit only if that switcher falls short in ways this would fix.

## The idea

KWin has its own task switcher (TabBox) with pluggable QML layouts (`kwin/tabbox/<name>/contents/ui/main.qml`, picked in System Settings → Window Management → Task Switcher). Instead of zee drawing Alt-Tab, ship a TabBox layout styled from zee's theme tokens: the same token export as the QML lock screen (0000 Phase 4) and the QML overview (0000 §6).

## What it would give us

- **Live window thumbnails** (`KWin.WindowThumbnail`), which GPUI can't show (KWin doesn't offer `ext-image-copy-capture`, and GPUI can't display PipeWire/dmabuf frames; 0000 §6).
- KWin's own keyboard handling (holding the modifier, reverse with Shift, per-desktop filters, multiple screens), which is mature and needs nothing unbound.
- No hand-off over D-Bus between a key press and the switcher appearing.

## What it costs

- **It isn't GPUI.** The look has to be matched by hand from the tokens, and any interaction polish we add to zee's components doesn't carry over.
- **KWin only.** niri still needs the GPUI switcher, so there would be two to keep alike.
- Another QML artifact to package and install alongside the lock screen.

## If accepted

- Build it after the token export exists (it's needed for the lock screen anyway).
- It could take the "Alt-Tab with thumbnails" role on KWin and leave the GPUI switcher for niri, or become a separate "overview" binding while Alt-Tab stays GPUI.
