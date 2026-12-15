# Vision

zee is a Linux desktop shell with the polish and developer experience of Apple's UIKit, built on GPUI and styled with Zed's design language.

**For users:** a beautiful, coherent desktop. Every surface (panel, launcher, notifications, quick settings, lock screen) feels like one product: same tokens, same motion, same type. Plasma-class capability without Plasma's visual inconsistency.

**For developers:** a shell people want to build on. Declarative, typed Rust APIs that hide Wayland the way UIKit hides the window server. You describe a surface ("top edge, full width, reserves space") and lay out views; zee resolves screens, scales and placement. Fast rebuilds, nested-compositor test loops, scriptable input and screenshots.

**Principles**
- One look: Zed's `ui`/`theme` tokens everywhere; non-GPUI parts (KWin effects, lock screen) consume the exported tokens.
- The platform is the authority: compositor-decided sizes, fractional scale, real output geometry. Fix the framework (GPUI) instead of working around it in the shell, and send the fixes upstream.
- Portable by default: KWin first, niri always reachable; compositor-specific features are optional capabilities.
- Small, honest abstractions: hide protocol detail, never hide behavior.
