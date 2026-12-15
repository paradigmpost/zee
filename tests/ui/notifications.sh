# Notifications (notifications.rs): zee serves org.freedesktop.Notifications
# in the nested session's bus; notify-send and gdbus play the apps.
# Layout assumption: cards are 360 px wide, stacked from the top-right corner
# of the focused output, 12 px in from its right edge and 44 px from its top
# (4 px margin + 8 px shadow room, below the 32 px panel). Newest on top.
right=$(( OUT_X[0] + OUT_W[0] - 12 ))
body_x=$(( right - 200 )); body_y=60
close_x=$(( right - 24 )); close_y=68
send() { notify-send -p -a "zee test" "$@"; }
close_call() {
    gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications \
        --method org.freedesktop.Notifications.CloseNotification "$1" >/dev/null
}
away() { input move $(( OUT_X[0] + OUT_W[0] / 2 )) $(( OUT_H[0] / 2 )) sleep 200; }
expect 'serving notifications as org.freedesktop.Notifications'
# The stack opens on the focused output: put the pointer on the first one.
away

step show
id=$(send "Hello" "Some <b>bold</b> &amp; plain text")
expect "notification: id=$id app=\"zee test\" summary=\"Hello\" urgency=1 timeout=8000ms"
sleep 0.5
shot 1-show

step click-dismisses
click $body_x $body_y
expect "notification closed: id=$id reason=2"

step close-button
id=$(send -t 0 "Close me")
expect "notification: id=$id .*timeout=never"
sleep 0.5
click $close_x $close_y
expect "notification closed: id=$id reason=2"

step expires
# Away from the cards: hovering one pauses its timeout.
away
id=$(send -t 800 "Short")
expect "notification: id=$id "
sleep 1.5
expect "notification closed: id=$id reason=1"

step close-call
id=$(send -t 0 "Closed by the app")
expect "notification: id=$id "
close_call "$id"
expect "notification closed: id=$id reason=3"

step replace
id=$(send -t 0 "First")
send -r "$id" -t 0 "Second" >/dev/null
expect "notification: id=$id .*summary=\"Second\""
sleep 0.5
shot 2-replaced
close_call "$id"
expect "notification closed: id=$id reason=3"
reject "notification closed: id=$id reason=1"

step critical
id=$(send -u critical "Critical" "Stays until dismissed")
expect "notification: id=$id .*urgency=2 timeout=never"
sleep 0.5
shot 3-critical
click $body_x $body_y
expect "notification closed: id=$id reason=2"

step default-action
timeout 10 notify-send --wait -a "zee test" -t 0 -A default=Open -A later=Later "Act on me" "Click the card" >"$dir/action.txt" &
waiter=$!
expect 'summary="Act on me"'
sleep 0.5
shot 4-actions
click $body_x $body_y
expect 'notification action: id=[0-9]+ key=default'
wait $waiter
grep -qx default "$dir/action.txt" || fail "notify-send got '$(cat "$dir/action.txt")', want default"

step stack
for n in 1 2 3; do send -t 0 "Stacked $n" >/dev/null; done
expect 'summary="Stacked 3"'
sleep 0.5
shot 5-stack
zee_msg notifications-clear
expect 'notification closed: .*reason=2'
