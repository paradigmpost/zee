# Power actions (plans/0001 §5): `zee msg` commands and the gear menu's power
# section. script/nested sets ZEE_POWER_DRY_RUN, so zee only logs: the nested
# session shares this machine's system bus.

step commands
# No ksmserver in the nested session: niri ends its own session; everything
# else goes to logind.
logout_route=logind; [[ $COMPOSITOR == niri ]] && logout_route=niri
# niri locks with zee's own locker, for real: tests/ui/lock.sh.
if [[ $COMPOSITOR == kwin ]]; then
    zee_msg lock;  expect 'power: would lock via logind'
fi
zee_msg suspend;   expect 'power: would suspend via logind'
zee_msg log-out;   expect "power: would log-out via $logout_route"
zee_msg restart;   expect 'power: would restart via logind'
zee_msg shut-down; expect 'power: would shut-down via logind'

step menu-confirms
# KWin only: in nested niri, virtual-keyboard keys don't reach a panel popup
# (see menu.sh).
if [[ $COMPOSITOR == kwin ]]; then
    gear_x=$(( OUT_X[0] + OUT_W[0] - 18 ))
    open_restart() {
        click $gear_x 16
        expect 'popover opened: item=quick-settings'
        # Down from Night Light: Display Configuration, Power Profile, Lock
        # Screen, Suspend, Log Out…, Restart….
        for _ in 1 2 3 4 5 6; do key 108 150; done
        key 28                                  # enter
        expect 'power: confirm restart\?'
    }
    open_restart
    shot 1-confirm
    reject 'power: would restart'
    key 108 150; key 28                         # the action is selected: down to Cancel, enter
    expect 'power: cancelled restart'
    key 1                                       # escape
    expect 'popover closed: item=quick-settings'

    open_restart
    key 28                                      # enter on "Restart"
    expect 'power: would restart via logind'
    expect 'popover closed: item=quick-settings'
fi
