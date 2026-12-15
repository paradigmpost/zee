# 0006 — zee's shell surfaces show up in KWin's window search

Status: **done (2026-12-15), no upstream change needed.** Found 2026-12-15 (`0003`'s findings); checked on nested KWin 6.8.3 and 6.8.4.

## What happens

KWin's window search, `/WindowsRunner` (the "Windows" source in KRunner, and anything else that asks it), returns zee's layer-shell surfaces as windows. Searching "zee" with one zee on two outputs gave four results, each a blank "Activate running window on Desktop 1":

| Surface | `layer` | Size |
|---|---|---|
| Background (`background.rs`), per output | 0 (desktop) | the whole output |
| Panel (`panel.rs`), per output | 3 (dock) | output width × 32 |

From `getWindowInfo`, all four have `resourceClass: zee`, `caption: ""`, `type: 0`, and `skipTaskbar`, `skipSwitcher`, `skipPager` all **true**. So KWin's task switcher and taskbars (and zee's own window list, which reads `org_kde_plasma_window_management`) already leave them out. Only the search doesn't: it matches the app name and ignores the skip flags. Popovers weren't checked; they're shorter-lived, but likely match too while open.

Impact: small. zee's launcher doesn't use KRunner, so these only show when someone runs KRunner (still installed, and bound to Alt+Space by default) and types "zee", or a tool built on the runner. Activating one does nothing useful.

## Cause and fix (2026-12-15)

KWin's runner (`src/plugins/krunner-integration/windowsrunnerinterface.cpp`, unchanged on master) already lists only normal windows (`isNormalWindow()`). The bug was zee's: KWin types a layer surface by its **namespace** (`scopeToType` in `src/layershellv1window.cpp`): `desktop`, `dock`, `notification`, `critical-notification`, `on-screen-display`, `tooltip`, `dialog`, `splash`, `utility`; anything else is Normal. zee's `zee-background` and `zee-panel` were Normal windows to KWin, hence `type: 0` above.

Fix: the background's namespace is `desktop` and the panel's `dock`. `tests/ui/window-search.sh` checks that `Match "zee"` returns nothing.

That also makes KWin treat them as what they are everywhere else that looks at window types (Show Desktop, effects that draw the desktop window as the background).

Left, not needed for the search:
- The launcher and switcher (`zee-launcher`, `zee-switcher`) are still Normal while open. Short-lived, and they're focused while open, so a search can't run then.
- Notifications and the OSD could be `notification` and `on-screen-display`, which KWin's popup effects animate; try when there's a reason.
- On niri the namespace is only a name for layer rules (`layer-rule` `match namespace=`): `desktop` and `dock` no longer say "zee". If that matters, pick the namespace per compositor.

## Done when

- ~~KWin's window search doesn't return zee's surfaces, and `tests/ui/` checks it.~~ Done 2026-12-15.
