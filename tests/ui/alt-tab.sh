# Alt-Tab: the switcher overlay (crates/shell/src/switcher.rs). The real
# compositor binds Alt+Tab to `zee msg switcher-next`; here Alt (56) is held
# with zee-dev-input around that command instead. Tab = 15, Left Shift = 42,
# Esc = 1, Enter = 28.

# Screenshots while Alt is held run inside zee-dev-input (exec): via bash, so
# they can use the driver's shot().
export -f shot; export dir OUT COMPOSITOR
held_shot() { echo "bash -c 'shot $1'"; }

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

# Holding Alt: KWin only. niri 26.04 (older smithay) sends a virtual
# keyboard's modifiers only to the surface focused at the time, and tells the
# overlay the physical keyboard's state when it gains focus (Alt up), so the
# switcher commits at once, like a quick tap. A physical Alt held on niri
# should behave as on KWin (to check by hand).
if [[ $COMPOSITOR == kwin ]]; then
    step tab-twice-selects-third
    alt_tab key 15 sleep 200 exec "$(held_shot 1-open)" sleep 300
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
    [[ $COMPOSITOR == kwin ]] && expect 'focused window: title="Gamma"'
    reject 'focused window: title="(Alpha|Beta)"'
    shot 2-cancelled

    step enter-commits
    alt_tab key 15 sleep 200 key 28 sleep 200
    expect 'switcher committed: title="Beta"'
    expect 'focused window: title="Beta"'
    # Beta, Gamma, Alpha.
fi

step previous-selects-last
input keydown 56 exec "$ZEE msg switcher-previous" keyup 56 sleep 400
expect 'switcher opened: selected="Alpha"'
expect 'focused window: title="Alpha"'
# Alpha, Beta, Gamma.

# niri has no minimizing.
if [[ $COMPOSITOR == kwin ]]; then
    step minimized-window-is-restored
    script="$dir/minimize.js"
    echo 'for (const w of workspace.windowList()) if (w.caption === "Beta") w.minimized = true;' >"$script"
    id=$(qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript "$script" zee-minimize)
    qdbus6 org.kde.KWin "/Scripting/Script$id" org.kde.kwin.Script.run >/dev/null
    sleep 0.5
    alt_tab exec "$(held_shot 3-minimized)" sleep 300
    expect 'switcher committed: title="Beta"'
    expect 'focused window: title="Beta"'
fi
