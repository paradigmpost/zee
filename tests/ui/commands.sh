# zee msg: commands over the session bus.
step ping
zee_msg ping
expect 'command: ping'

step unknown-command-fails
"$ZEE" msg no-such-command >>"$dir/msg.log" 2>&1 && fail "unknown command succeeded"
grep -q 'unknown command' "$dir/msg.log" || fail "no 'unknown command' error"

step key-held-around-a-command
if [[ $COMPOSITOR == kwin ]]; then
    input keydown 56 exec "$ZEE msg ping" keyup 56
    expect 'command: ping'
fi
