# 0006 — zee's shell surfaces show up in KWin's window search

Status: **open, small.** Found 2026-12-15 (`0003`'s findings); checked on nested KWin 6.8.3 the same day.

## What happens

KWin's window search, `/WindowsRunner` (the "Windows" source in KRunner, and anything else that asks it), returns zee's layer-shell surfaces as windows. Searching "zee" with one zee on two outputs gave four results, each a blank "Activate running window on Desktop 1":

| Surface | `layer` | Size |
|---|---|---|
| Background (`background.rs`), per output | 0 (desktop) | the whole output |
| Panel (`panel.rs`), per output | 3 (dock) | output width × 32 |

From `getWindowInfo`, all four have `resourceClass: zee`, `caption: ""`, `type: 0`, and `skipTaskbar`, `skipSwitcher`, `skipPager` all **true**. So KWin's task switcher and taskbars (and zee's own window list, which reads `org_kde_plasma_window_management`) already leave them out. Only the search doesn't: it matches the app name and ignores the skip flags. Popovers weren't checked; they're shorter-lived, but likely match too while open.

Impact: small. zee's launcher doesn't use KRunner, so these only show when someone runs KRunner (still installed, and bound to Alt+Space by default) and types "zee", or a tool built on the runner. Activating one does nothing useful.

## Options

1. **Fix KWin's runner upstream (preferred).** It should skip windows that skip the taskbar or switcher, or layer-shell windows outright, as the task switcher does. ⚠ Read `src/plugins/windowsrunner/` in KWin first: check what it filters today and whether there's a reason it doesn't use the skip flags.
2. **Work around it in zee:** nothing on the client side changes how KWin's runner matches a layer surface, short of renaming zee's app id, which would only hide it from the search "zee". Not worth it.
3. On `0005`'s logins without Plasma, KRunner isn't started at all. That makes this a "Plasma (zee)" issue, unless something else uses the runner.

## Done when

- KWin's window search doesn't return zee's surfaces (upstream fix merged, or carried until it is), and `tests/ui/` checks it: `Match "zee"` on `/WindowsRunner` returns nothing while zee is running with no windows of its own.
