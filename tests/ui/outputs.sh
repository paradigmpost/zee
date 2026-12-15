# One panel per output, and each panel's menu opens on its own output.
step panels
[[ $COMPOSITOR == niri ]] || (( ${#OUT_ID[@]} == 2 )) || fail "expected 2 panels, got ${#OUT_ID[@]}"
for i in "${!OUT_ID[@]}"; do
    (( OUT_W[i] > 0 && OUT_H[i] > 0 )) || fail "output ${OUT_ID[i]} has an empty size"
done

step menu-on-last-output
last=$(( ${#OUT_ID[@]} - 1 ))
click $(( OUT_X[last] + OUT_W[last] - 18 )) 16
expect "popover opened: item=quick-settings display=${OUT_ID[last]}"
shot 1-last-output

step tray-state-is-shared
# Tray items are app-wide: Night Light toggled on the first output reads as on
# from the last output's menu, so toggling it there turns it off.
gear0=$(( OUT_X[0] + OUT_W[0] - 18 )); gearN=$(( OUT_X[last] + OUT_W[last] - 18 ))
click $(( OUT_X[0] + OUT_W[0] / 2 )) 16      # close the menu left open above
click $gear0 16
click $(( gear0 - 100 )) 70                    # Night Light row
expect 'night light toggled: true'
click $gearN 16
click $(( gearN - 100 )) 70
expect 'night light toggled: false'
