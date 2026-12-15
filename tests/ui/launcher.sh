# The app launcher (crates/shell/src/launcher): desktop entries, search, launch.
# Test entries go in the session's throwaway $XDG_DATA_HOME; the launcher
# rescans on every open. Their names start with "0" so that they sort before
# the system's apps when the query is empty (niri can't type a query).
apps="$XDG_DATA_HOME/applications"
tag="zee-launcher-test-$$"
mkdir -p "$apps/zee-test"
entry() { # file name exec [extra lines]
    printf '[Desktop Entry]\nType=Application\nName=%s\nGenericName=Test Window\nKeywords=zeetest;\nExec=%s\n%s' \
        "$2" "$3" "${4:-}" >"$apps/$1"
}
# Icons by absolute path (allowed by the spec), so the test doesn't depend on
# the installed icon themes: a plain SVG and a gzipped one (.svgz, as Breeze ships).
icons="$XDG_DATA_HOME/zee-test-icons"
mkdir -p "$icons"
icon_svg() { # fill
    printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="1" y="1" width="14" height="14" rx="3" fill="%s"/></svg>' "$1"
}
icon_svg '#e5a50a' >"$icons/one.svg"
icon_svg '#3584e4' | gzip -c >"$icons/two.svgz"
entry zee-test/one.desktop "0 Launcher Test" "$BIN/zee-dev-window --title Launched --app-id $tag %U" "Icon=$icons/one.svg"
entry zee-test/two.desktop "0 Launcher Test Two" "$BIN/zee-dev-window --title \"Launched Two\" --app-id $tag" "Icon=$icons/two.svgz"
entry zee-test-hidden.desktop "0 Launcher Hidden" "$BIN/zee-dev-window" "NoDisplay=true"
trap 'pkill -f -- "--app-id $tag"; for pid in "${windows[@]}"; do kill "$pid" 2>/dev/null; done' EXIT

# The palette's position, from `launcher opened`, in session coordinates.
palette() {
    local d x y w
    read -r d x y w < <(sed -nE 's/.*launcher opened: display=([0-9]+) x=([-0-9.]+) y=([-0-9.]+) w=([0-9.]+).*/\1 \2 \3 \4/p' "$LOG" | tail -1)
    PX=$x; PY=$y; PW=$w
    for i in "${!OUT_ID[@]}"; do
        [[ "${OUT_ID[i]}" == "$d" ]] && { PX=$(( x + OUT_X[i] )); PY=$(( y + OUT_Y[i] )); }
    done
}
# Layout (launcher/mod.rs): a 36 px query row, a divider, 4 px padding, then
# rows; this is the middle of the first one.
first_row_y() { echo $(( PY + 36 + 1 + 4 + 14 )); }

step open
zee_msg launcher
expect 'launcher opened: display=[0-9]+ x=[0-9]+ y=[0-9]+ w=[0-9]+'
expect 'launcher entries: count=[1-9][0-9]* with_icons=[1-9]'
expect 'launcher matches: query="" count=[0-9]+ top=\[zee-test-one.desktop,zee-test-two.desktop'
reject 'zee-test-hidden'
shot 1-open

step toggle-closes
zee_msg launcher
expect 'launcher closed'

step click-outside-closes
zee_msg launcher
expect 'launcher opened'
click $(( OUT_X[0] + 20 )) $(( OUT_Y[0] + OUT_H[0] - 20 ))
expect 'launcher closed'
reject 'launched:'

step click-entry-launches
zee_msg launcher
expect 'launcher opened'
expect 'launcher matches: query="" .*top=\[zee-test-one.desktop'
palette
click $(( PX + PW / 2 )) "$(first_row_y)"
expect "launched: id=zee-test-one.desktop exec=$BIN/zee-dev-window --title Launched --app-id $tag\$"
# The nested session's private bus has no systemd: no scope, launched anyway.
expect 'app scope: pid=[0-9]+ none'
expect 'launcher closed'
[[ $COMPOSITOR == kwin ]] && expect 'focused window: title="Launched"'
shot 2-launched-by-click
pkill -f -- "--app-id $tag"; sleep 0.5

# The rest needs a keyboard (niri has no virtual keyboard).
requires kwin

step type-to-search
zee_msg launcher
expect 'launcher opened'
type_text "launcher test"
expect 'launcher matches: query="launcher test" count=2 top=\[zee-test-one.desktop,zee-test-two.desktop\]'
shot 3-typed

step keyboard-select-and-launch
key 108                   # down: the second match
key 28                    # enter
expect "launched: id=zee-test-two.desktop exec=$BIN/zee-dev-window --title Launched Two --app-id $tag\$"
expect 'launcher closed'
expect 'focused window: title="Launched Two"'
shot 4-launched-two

step keywords-and-escape
zee_msg launcher
expect 'launcher opened'
type_text "zeetest"
expect 'launcher matches: query="zeetest" count=2 '
type_text "x"
expect 'launcher matches: query="zeetestx" count=0 '
shot 5-no-matches
key 1                     # escape
expect 'launcher closed'
reject 'launched:'

step recent-first
# Launched last, "Two" now leads the empty query.
zee_msg launcher
expect 'launcher matches: query="" .*top=\[zee-test-two.desktop,zee-test-one.desktop'
key 1
expect 'launcher closed'
