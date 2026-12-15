# The window list: the panel's dropdown of open windows (window_list.rs).
# On niri, keyboard steps inside the popup are left out (see menu.sh), and so
# are minimizing and adding desktops (KWin-specific).
kwin() { [[ $COMPOSITOR == kwin ]]; }
kdesktops() { qdbus6 org.kde.KWin /VirtualDesktopManager "org.kde.KWin.VirtualDesktopManager.$@" >/dev/null; }
# Runs a line of KWin script (JavaScript) in the nested KWin.
kwin_script() {
    local file="$dir/script-$RANDOM.js"
    echo "$1" >"$file"
    qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript "$file" >/dev/null
    qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.start >/dev/null
    sleep 0.5
}
# Layout (panel.rs): workspace buttons (24 px, 2 px apart) from x=8, then
# 12 px, then the window list's button; the list opens below it, left edges
# aligned, rows 20 px apart from y=49.
# niri starts with two: the first and an empty one after it.
if kwin; then workspaces=1; else workspaces=2; fi
list_left() { echo $(( OUT_X[0] + 8 + workspaces * 26 - 2 + 12 )); }
open_list() { click $(( $(list_left) + 20 )) 16; }
row() { click $(( $(list_left) + 40 )) $(( 49 + $1 * 20 )); }
# Clicks TITLE's row, as placed by the list's latest "entries" log line.
row_of() {
    local entries i=0 title
    entries=$(since | sed -nE 's/.*window list: entries=\[(.*)\]$/\1/p' | tail -1)
    while IFS= read -r title; do
        [[ "$title" == "\"$1\"" ]] && { row $i; return; }
        (( ++i ))
    done < <(sed 's/", "/"\n"/g' <<<"$entries")
    fail "no row for $1 in [$entries]"
}

step open
window Alpha
window Beta
window Gamma
expect 'focused window: title="Gamma"'
open_list
expect "popover opened: item=window-list display=${OUT_ID[0]}"
expect 'window list: entries=\["Gamma", "Beta", "Alpha"\]'
shot 1-open

step choose-by-click
row 2
expect 'window list: chose title="Alpha"'
expect 'focused window: title="Alpha"'
expect 'popover closed: item=window-list'
shot 2-alpha-chosen

step most-recent-first
open_list
expect 'window list: entries=\["Alpha", "Gamma", "Beta"\]'

step choose-by-keyboard
if kwin; then
    # The first row (the focused window) starts selected.
    key 108; key 108          # down, down: Alpha -> Gamma -> Beta
    shot 3-keys
    key 28                    # enter
else
    row 2
fi
expect 'window list: chose title="Beta"'
expect 'focused window: title="Beta"'
expect 'popover closed: item=window-list'

if kwin; then
    step escape
    open_list
    key 1
    expect 'popover closed: item=window-list'
    reject 'window list: chose'
    # KWin focuses no window when the panel lets go of the keyboard; zee
    # gives focus back to the window that had it (compositor.rs FocusReturn).
    expect 'focus returned: window='
    expect 'focused window: title="Beta"'
fi

step button-toggles
open_list
open_list
expect 'popover opened: item=window-list'
expect 'popover closed: item=window-list'
reject 'window list: chose'

step gear-replaces-list
open_list
click $(( OUT_X[0] + OUT_W[0] - 18 )) 16
expect 'popover closed: item=window-list'
expect 'popover opened: item=quick-settings'
open_list
expect 'popover closed: item=quick-settings'
expect 'popover opened: item=window-list'
open_list
expect 'popover closed: item=window-list'

step updates-while-open
open_list
expect 'window list: entries=\["Beta", "Alpha", "Gamma"\]'
close_window Gamma
expect 'window list: entries=\["Beta", "Alpha"\]'
shot 4-gamma-gone
# KWin may move focus when a window closes, which dismisses the popup; if it
# is still open, a click on the desktop closes it.
click $(( OUT_X[0] + OUT_W[0] / 2 )) $(( OUT_H[0] / 2 ))
expect 'popover closed: item=window-list'

if ! kwin; then
    step other-workspace
    click $(( OUT_X[0] + 8 + 12 + 26 )) 16      # the empty second workspace
    expect 'workspace: id=.* position=1 active=true'
    window Remote
    expect 'focused window: title="Remote"'
    workspaces=3                                # niri adds a new empty one
    click $(( OUT_X[0] + 8 + 12 )) 16           # back to the first
    expect 'workspace: id=.* position=0 active=true'
    step choose-on-other-workspace
    open_list
    expect 'window list: entries=\["Beta", "Remote", "Alpha"\]'
    shot 6-other-workspace
    row_of Remote
    expect 'window list: chose title="Remote"'
    expect 'focused window: title="Remote"'
    expect 'workspace: id=.* position=1 active=true'
    return 0 2>/dev/null || exit 0
fi

step minimized
kwin_script 'workspace.windowList().filter(w => w.caption == "Alpha").forEach(w => w.minimized = true);'
open_list
expect 'window list: entries=\["Beta", "Alpha"\]'
shot 5-minimized
row 1
expect 'window list: chose title="Alpha"'
expect 'focused window: title="Alpha"'

step other-workspace
kdesktops createDesktop 1 Two
workspaces=2
expect 'workspace: id=.* name="Two" position=1 active=false'
click $(( OUT_X[0] + 8 + 12 + 26 )) 16          # activate Two
expect 'workspace: id=.* name="Two" position=1 active=true'
window Remote
expect 'focused window: title="Remote"'
click $(( OUT_X[0] + 8 + 12 )) 16               # back to the first
expect 'workspace: id=.* position=0 active=true'
step choose-on-other-workspace
open_list
# Whether KWin refocused Alpha after the switch back varies.
expect 'window list: entries=\["(Alpha", "Remote|Remote", "Alpha)", "Beta"\]'
shot 6-other-workspace
row_of Remote
expect 'window list: chose title="Remote"'
expect 'focused window: title="Remote"'
expect 'workspace: id=.* name="Two" position=1 active=true'

# Scenarios share the session: leave one desktop, as found.
two=$(sed -nE 's/.*workspace: id=([^ ]+) name="Two".*/\1/p' "$LOG" | tail -1)
kdesktops removeDesktop "$two"
