# Locking when idle on niri (crates/shell/src/idle.rs, plans/0005 1.2), with
# the timeout cut to 6 s (zee starts its timer at launch; the scenario's
# first step starts about 2 s later). Unlocks with the stand-in password (script/nested
# keeps the real PAM out of reach).
requires niri
# zee-env: ZEE_IDLE_LOCK_SECS=6
# zee-env: ZEE_LOCK_TEST_PASSWORD=hunter2

step idle-locks
sleep 5
expect 'idle: idle for 6s'
expect 'screensaver: locking \(idle\)'
expect 'screensaver: locked'
expect 'lock: prompt'

step unlocks
type_text hunter2; key 28
expect 'screensaver: unlocked'
