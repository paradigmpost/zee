# zee's niri lock screen (plans/0005 1.2): `zee msg lock` and
# org.freedesktop.ScreenSaver start `zee lock-screen`, which locks the session
# (ext-session-lock-v1) and unlocks on the right password. The password goes
# to a stand-in authenticator (ZEE_LOCK_TEST_PASSWORD, debug builds only): the
# real PAM is never asked. logind isn't involved: nested sessions share this
# machine's system bus. No screenshots: niri doesn't capture a locked screen.
requires niri
# zee-env: ZEE_LOCK_TEST_PASSWORD=hunter2

screensaver() {
    gdbus call --session --dest org.freedesktop.ScreenSaver \
        --object-path /org/freedesktop/ScreenSaver \
        --method "org.freedesktop.ScreenSaver.$1" "${@:2}" 2>>"$dir/msg.log"
}
locker_pid() { pgrep -f "$ZEE lock-screen" | head -1; }
# Types only to the stand-in authenticator: never to the real PAM, where a
# wrong password counts against this machine's account (pam_faillock).
type_password() {
    local which
    which=$(grep -oE 'lock: (stand-in authenticator|PAM service)' "$LOG" | tail -1)
    if [[ $which != 'lock: stand-in authenticator' ]]; then
        fail "not the stand-in authenticator: not typing"; exit 1
    fi
    type_text "$1"; key 28
}

step preview
# The same screen in a window, to see it: niri won't capture a locked one.
# The preview never asks PAM; it takes the test password, given here too.
# Its own log: zee's isn't opened for appending, so lines added there get lost.
ZEE_LOCK_TEST_PASSWORD=hunter2 "$ZEE" lock-screen --preview >/dev/null 2>"$dir/preview.log" &
preview_pid=$!
for _ in $(seq 30); do grep -q 'lock: prompt' "$dir/preview.log" && break; sleep 0.1; done
grep -q 'lock: stand-in authenticator' "$dir/preview.log" ||
    { fail "the preview isn't using the stand-in authenticator"; exit 1; }
sleep 1; shot 1-preview
type_text wrong; key 28
for _ in $(seq 30); do grep -q 'lock: failed: Wrong password' "$dir/preview.log" && break; sleep 0.1; done
grep -q 'lock: failed: Wrong password' "$dir/preview.log" || fail "the preview didn't fail a wrong password"
sleep 0.5; shot 2-preview-wrong
kill "$preview_pid"; wait "$preview_pid" 2>/dev/null

step locks
zee_msg lock
expect 'power: lock via zee'
expect 'screensaver: locking \(power\)'
expect 'lock: locked'
expect 'screensaver: locked'
expect 'lock: prompt'
[[ $(screensaver GetActive) == "(true,)" ]] || fail "GetActive isn't true"

step wrong-password
type_password wrong
expect 'lock: failed: Wrong password'
expect 'lock: prompt'

step unlocks
type_password hunter2
expect 'lock: unlocked'
expect 'screensaver: unlocked'
[[ $(screensaver GetActive) == "(false,)" ]] || fail "GetActive isn't false"
[[ -z $(locker_pid) ]] || fail "the locker is still running"

step dbus-lock
screensaver Lock >/dev/null
expect 'screensaver: locking \(ScreenSaver.Lock\)'
expect 'screensaver: locked'

step locker-crash
# The compositor keeps the session locked; zee starts a new locker.
kill -9 "$(locker_pid)"
expect 'screensaver: the locker exited .* restarting'
expect 'lock: locked'
expect 'lock: prompt'
type_password hunter2
expect 'screensaver: unlocked'

step inhibit
# gdbus exits straight after the call: its inhibition goes with it.
cookie=$(screensaver Inhibit test-app "a test" | sed -nE 's/.* ([0-9]+),\)/\1/p')
[[ -n $cookie ]] || fail "Inhibit returned no cookie"
expect "screensaver: inhibit app=\"test-app\" cookie=$cookie"
expect "screensaver: uninhibit cookie=$cookie \(owner gone\)"
