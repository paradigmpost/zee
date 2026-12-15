# Workspaces and the focused window's title, from the compositor backend.
# Layout (panel.rs render_workspaces): 24 px buttons, 2 px apart, from x=8.
workspace_x() { echo $(( OUT_X[0] + 8 + 12 + $1 * 26 )); }

if [[ $COMPOSITOR == niri ]]; then
    # niri: per-output, dynamic workspaces (always one empty one at the end).
    expect 'compositor backend: niri'
    expect "panel ready: .* output=[^?]"
    expect 'workspace: id=.* position=0 active=true'

    step focused-title
    window Alpha
    expect 'focused window: title="Alpha"'
    shot 1-alpha

    step activate-by-click
    click $(workspace_x 1) 16
    expect 'workspace: id=.* position=1 active=true'
    expect 'focused window: none'
    shot 2-second-active

    step back-by-click
    click $(workspace_x 0) 16
    expect 'workspace: id=.* position=0 active=true'
    expect 'focused window: title="Alpha"'

    step window-closed
    window Beta
    expect 'focused window: title="Beta"'
    close_window Beta
    expect 'focused window: title="Alpha"'
    return 0 2>/dev/null || exit 0
fi

kdesktops() { qdbus6 org.kde.KWin /VirtualDesktopManager "org.kde.KWin.VirtualDesktopManager.$@" >/dev/null; }
# Before the first step: expectations see the whole log so far.
expect 'compositor backend: kwin'
expect 'workspace: id=.* position=0 active=true'

step created
kdesktops createDesktop 1 Two
kdesktops createDesktop 2 Three
expect 'workspace: id=.* name="Two" position=1 active=false'
expect 'workspace: id=.* name="Three" position=2 active=false'
shot 1-three-workspaces

step activate-by-click
click $(workspace_x 2) 16
expect 'workspace: id=.* name="Three" position=2 active=true'
shot 2-third-active

step removed
two=$(sed -nE 's/.*workspace: id=([^ ]+) name="Two".*/\1/p' "$LOG" | tail -1)
kdesktops removeDesktop "$two"
expect "workspace removed: id=$two"
expect 'workspace: id=.* name="Three" position=1 active=true'

step focused-title
window Alpha
expect 'focused window: title="Alpha"'
window Beta
expect 'focused window: title="Beta"'
shot 3-beta-focused
close_window Beta
expect 'focused window: (title="Alpha"|none)'
