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
