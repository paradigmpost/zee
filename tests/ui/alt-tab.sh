# Alt-Tab: the switcher overlay (crates/shell/src/switcher.rs). The real
# compositor binds Alt+Tab to `zee msg switcher-next`; here Alt (56) is held
# with zee-dev-input around that command instead. Tab = 15, Left Shift = 42,
# Esc = 1, Enter = 28. KWin only: niri has no window data until Phase 3 and
# no virtual keyboard.
requires kwin

# Holds Alt, opens the switcher, runs more zee-dev-input steps, releases Alt.
alt_tab() { input keydown 56 exec "$ZEE msg switcher-next" sleep 500 "$@" keyup 56 sleep 400; }

window Alpha
window Beta
window Gamma
expect 'focused window: title="Gamma"'
# Most recently focused first: Gamma, Beta, Alpha.

step quick-switch
input keydown 56 exec "$ZEE msg switcher-next" keyup 56 sleep 400
expect 'switcher opened: selected="Beta" count=3'
expect 'switcher committed: title="Beta"'
expect 'focused window: title="Beta"'

step quick-switch-back
input keydown 56 exec "$ZEE msg switcher-next" keyup 56 sleep 400
expect 'switcher committed: title="Gamma"'
expect 'focused window: title="Gamma"'
# Gamma, Beta, Alpha.

step tab-twice-selects-third
alt_tab key 15 sleep 200 exec "spectacle -b -n -f -o $dir/1-open.png" sleep 300
expect 'switcher selected: title="Alpha"'
expect 'switcher committed: title="Alpha"'
expect 'focused window: title="Alpha"'
# Alpha, Gamma, Beta.

step shift-tab
alt_tab key 15 keydown 42 key 15 keyup 42 sleep 200
expect 'switcher selected: title="Beta"'
expect 'switcher selected: title="Gamma"'
expect 'switcher committed: title="Gamma"'
expect 'focused window: title="Gamma"'
# Gamma, Alpha, Beta.

step escape-cancels
alt_tab key 1 sleep 200
expect 'switcher cancelled'
reject 'switcher committed'
# KWin deactivates Gamma while the overlay has the keyboard, then gives it back.
expect 'focused window: title="Gamma"'
reject 'focused window: title="(Alpha|Beta)"'
shot 2-cancelled

step enter-commits
alt_tab key 15 sleep 200 key 28 sleep 200
expect 'switcher committed: title="Beta"'
expect 'focused window: title="Beta"'
# Beta, Gamma, Alpha.

step previous-selects-last
input keydown 56 exec "$ZEE msg switcher-previous" keyup 56 sleep 400
expect 'switcher opened: selected="Alpha"'
expect 'focused window: title="Alpha"'
# Alpha, Beta, Gamma.

step minimized-window-is-restored
script="$dir/minimize.js"
echo 'for (const w of workspace.windowList()) if (w.caption === "Beta") w.minimized = true;' >"$script"
id=$(qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript "$script" zee-minimize)
qdbus6 org.kde.KWin "/Scripting/Script$id" org.kde.kwin.Script.run >/dev/null
sleep 0.5
alt_tab exec "spectacle -b -n -f -o $dir/3-minimized.png" sleep 300
expect 'switcher committed: title="Beta"'
expect 'focused window: title="Beta"'
