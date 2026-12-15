# Session integration (plasma/session/): zee's KWin script, which zee sessions load
# at runtime (zee-kwin.js). The nested KWin has no global shortcuts
# (kglobalaccel), so this checks that the script loads and that its D-Bus call
# reaches zee; the shortcut swap itself (zee-session-kwin) needs a real Plasma
# session. It also checks the script's title-bar handling (plans/0003 §1).
requires kwin

kwin_scripting() { qdbus6 org.kde.KWin /Scripting "org.kde.kwin.Scripting.$1" "${@:2}"; }
# Loads FILE as KWin script PLUGIN and runs it.
load_script() {
    kwin_scripting loadScript "$1" "$2" >/dev/null
    kwin_scripting start >/dev/null
    sleep 0.5
}
unload_script() { kwin_scripting unloadScript "$1" >/dev/null; sleep 0.3; }
# Runs a line of KWin script (JavaScript) on the window titled $1 (as `w`).
on_window() {
    local file="$dir/on-window-$RANDOM.js"
    echo "workspace.windowList().filter(w => w.caption == \"$1\").forEach(w => { $2 });" >"$file"
    load_script "$file" "on-window-$RANDOM"
}
# A property of the window titled $1, from KWin's getWindowInfo, e.g. noBorder.
window_info() {
    local id
    id=$(busctl --user --json=short call org.kde.KWin /WindowsRunner org.kde.krunner1 Match s "$1" |
        grep -o "\"0_{[^}]*}\",\"$1\"" | grep -o '{[^}]*}' | head -1)
    [[ -n "$id" ]] || { echo "?"; return; }
    busctl --user --json=short call org.kde.KWin /KWin org.kde.KWin getWindowInfo s "$id" |
        grep -o "\"$2\":{\"type\":\"[a-z]\",\"data\":[^,}]*" | sed 's/.*"data"://'
}
# Waits up to 2 s for window $1's property $2 to be $3.
expect_info() {
    local value
    for _ in $(seq 20); do
        value=$(window_info "$1" "$2")
        [[ "$value" == "$3" ]] && return 0
        sleep 0.1
    done
    fail "$1: expected $2=$3, got $value"
}

step kwin-script-calls-zee
script="$dir/zee-kwin-test.js"
{ cat "$ROOT/plasma/session/zee-kwin.js"; echo 'run("ping");'; } >"$script"
load_script "$script" zee-kwin-test
expect 'command: ping'
unload_script zee-kwin-test

step title-bar-hidden-when-maximized
load_script "$ROOT/plasma/session/zee-kwin.js" zee-kwin
window Framed --decorations server
window Own --decorations client
shot 0-windows
expect_info Framed noBorder false
on_window Framed 'w.setMaximize(true, true);'
expect_info Framed maximizeHorizontal 2
expect_info Framed noBorder true
shot 1-maximized
on_window Framed 'w.setMaximize(false, false);'
expect_info Framed noBorder false

step half-maximized-keeps-title-bar
on_window Framed 'w.setMaximize(true, false);'
expect_info Framed maximizeVertical 1
sleep 0.3
expect_info Framed noBorder false
on_window Framed 'w.setMaximize(false, false);'

step own-title-bar-left-alone
# A window that draws its own title bar is left alone. (KWin would accept the
# noBorder flag for it, with no visible effect.)
before=$(window_info Own noBorder)
on_window Own 'w.setMaximize(true, true);'
expect_info Own maximizeHorizontal 2
sleep 0.3
expect_info Own noBorder "$before"
on_window Own 'w.setMaximize(false, false);'
expect_info Own noBorder "$before"

step borderless-on-purpose-stays
on_window Framed 'w.noBorder = true;'
expect_info Framed noBorder true
on_window Framed 'w.setMaximize(true, true);'
on_window Framed 'w.setMaximize(false, false);'
expect_info Framed maximizeHorizontal 0
expect_info Framed noBorder true
on_window Framed 'w.noBorder = false;'
expect_info Framed noBorder false

step restore-gives-frames-back
on_window Framed 'w.setMaximize(true, true);'
expect_info Framed noBorder true
unload_script zee-kwin
load_script "$ROOT/plasma/session/zee-kwin-restore.js" zee-kwin-restore
expect_info Framed noBorder false
unload_script zee-kwin-restore
on_window Framed 'w.setMaximize(false, false);'

step setting-off
# The setting lives in the script's own kwinrc section.
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group Script-zee-kwin --key hideMaximizedTitleBars false
qdbus6 org.kde.KWin /KWin org.kde.KWin.reconfigure >/dev/null
load_script "$ROOT/plasma/session/zee-kwin.js" zee-kwin
on_window Framed 'w.setMaximize(true, true);'
expect_info Framed maximizeHorizontal 2
sleep 0.3
expect_info Framed noBorder false
unload_script zee-kwin
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group Script-zee-kwin --key hideMaximizedTitleBars --delete
