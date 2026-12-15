# 0600 — Popovers sized to their content's natural width

Status: **later; not a blocker.** Split out of `0000-gpui-shell.md` Phase 3 on 2026-12-15. Today's workaround is enough: the window list sets a minimum width.

## Problem

`popover::FitToContent` (`crates/shell/src/popover.rs`) lays the content out inside the popup's current window, measures it and resizes the popup. Content is therefore constrained by the current width: a popover can shrink to its content, or grow to its content's *minimum* width, but never notices that its content would like to be wider. Rows that truncate (`min_w_0` + `truncate`) just get cut, as the window list's "Workspace 2" note was on niri.

Opening at a large guess and shrinking doesn't work either: Zed's `ContextMenu` fills the width it's given, so menus stay at the guess.

## Options

1. **Measure with an unconstrained layout pass:** lay the content out with `AvailableSpace::MaxContent` width (as `AnyElement::layout_as_root` allows) to get its natural size, then size the popup to that, capped by the output. Check that GPUI allows laying out the same view twice per frame, or measure a separate element.
2. **Ask each content view for its preferred width:** a `PreferredSize` trait on popover content (the window list knows its longest row). Simple, explicit, but every popover has to implement it.
3. **Cap and truncate:** keep a per-popover minimum and maximum width and accept truncation. This is today's state.

Prefer 1 if GPUI makes it clean; otherwise 2.

## Done when

A popover with wide content (a long window title, a workspace note) opens wide enough without a hand-set minimum, on KWin and niri, and `tests/ui/window-list.sh` checks it from a screenshot or a logged size.
