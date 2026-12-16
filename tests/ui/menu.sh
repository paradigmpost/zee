# The panel's gear menu: a grabbing xdg_popup anchored to the gear button.
# Layout assumption: the gear sits 18 px from the right edge of the first
# output; "Power Profile…" is the third row of the menu, below and left of it,
# and the power rows (Lock Screen … Shut Down…) end about 245 px down.
gear_x=$(( OUT_X[0] + OUT_W[0] - 18 )); gear_y=16
entry_x=$(( gear_x - 100 )); entry_y=120

step open
click $gear_x $gear_y
expect "popover opened: item=quick-settings display=${OUT_ID[0]}"
shot 1-open

step keyboard-navigation
# KWin only: in nested niri, virtual-keyboard keys don't reach a panel popup
# (the panel asks for keyboard focus while one is open, which niri requires;
# whether a real keyboard then works on niri is still to be checked by hand).
if [[ $COMPOSITOR == kwin ]]; then
    key 108; key 108          # down, down: Night Light -> Display Configuration -> Power Profile
    shot 2-keys
    key 28                    # enter
    expect 'power profile clicked'
    expect 'popover closed: item=quick-settings'
fi

step escape
if [[ $COMPOSITOR == kwin ]]; then
    click $gear_x $gear_y
    key 1                     # escape
    expect 'popover closed: item=quick-settings'
    shot 3-escape
fi

step outside-click
click $gear_x $gear_y
click $(( OUT_X[0] + OUT_W[0] / 2 )) $(( OUT_H[0] / 2 ))
expect 'popover closed: item=quick-settings'
shot 4-outside

step click-just-below
# The popup is sized to the menu: a click below its last row is outside. Not
# on a row: one of them locks the screen.
click $gear_x $gear_y
click $entry_x 290
expect 'popover closed: item=quick-settings'

step gear-toggles
click $gear_x $gear_y
click $gear_x $gear_y
expect 'popover opened: item=quick-settings'
expect 'popover closed: item=quick-settings'
shot 5-toggle

step panel-click
click $gear_x $gear_y
click $(( OUT_X[0] + OUT_W[0] / 2 )) 16
expect 'popover closed: item=quick-settings'

step entry-click
click $gear_x $gear_y
click $entry_x $entry_y
expect 'power profile clicked'
expect 'popover closed: item=quick-settings'
shot 6-entry
