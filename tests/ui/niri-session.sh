# The "Zee (niri)" session's niri config (niri/session/, plans/0005): niri
# accepts it, and what its bindings spawn reaches zee. Nested niri doesn't
# apply bindings to the test's virtual keyboard (those keys go straight to the
# focused client), so the scenario runs each binding's command as the config
# spells it; the keys themselves, and the session's systemd units, are
# checked on a real login.
requires niri
# zee-env: ZEE_LOCK_TEST_PASSWORD=hunter2

# Runs what the binding for key $1 spawns, from the rendered config.
run_binding() {
    local line args
    line=$(grep -E "^\s*${1//+/\\+}( |\{)" "$dir/zee-niri.kdl" | head -1)
    [[ -n "$line" ]] || { fail "no binding for $1"; return; }
    # The quoted words inside `spawn …;`.
    args=$(sed -nE 's/.*\{ *spawn ((\"[^\"]*\" *)+);.*/\1/p' <<<"$line")
    [[ -n "$args" ]] || { fail "$1 doesn't spawn: $line"; return; }
    eval "set -- $args"
    "$@" >>"$dir/msg.log" 2>&1 || fail "$1: $* failed"
    sleep 0.3
}

step config-loads
sed "s|@BINDIR@|$BIN|g" "$ROOT/niri/session/niri.kdl.in" >"$dir/zee-niri.kdl"
niri validate --config "$dir/zee-niri.kdl" >"$dir/validate.log" 2>&1 ||
    fail "niri rejects zee's config: $(tail -1 "$dir/validate.log")"
# niri reloads its config file when it changes: run with zee's from here on.
echo "include \"$dir/zee-niri.kdl\"" >>"$OUT/niri.kdl"
sleep 1

step launcher
run_binding Mod+D
expect 'command: launcher'
key 1
run_binding Mod+Space
expect 'command: launcher'
key 1

step volume
run_binding XF86AudioRaiseVolume
expect 'audio: volume=55%'
run_binding XF86AudioMute
expect 'audio: volume=55% muted=true'
run_binding XF86AudioMicMute
expect 'command: mic-mute'

step brightness
run_binding XF86MonBrightnessUp
expect 'command: brightness-up'
run_binding XF86MonBrightnessDown
expect 'command: brightness-down'
run_binding Shift+XF86MonBrightnessUp
expect 'command: brightness-up-small'
run_binding Shift+XF86MonBrightnessDown
expect 'command: brightness-down-small'

step switcher
window One; window Two
input keydown 56 sleep 100
run_binding Alt+Tab
expect 'switcher opened'
input keyup 56 sleep 400
expect 'switcher committed'

step lock
run_binding Super+Alt+L
expect 'command: lock'
expect 'lock: locked'
expect 'lock: prompt'
type_text hunter2; key 28
expect 'screensaver: unlocked'
