# The desktop background (background.rs): one per output, from $ZEE_WALLPAPER
# here (a real session falls back to Plasma's wallpaper, then a color).
# zee-env: ZEE_WALLPAPER=@ROOT@/tests/ui/assets/wallpaper.svg

expect "background ready: display=${OUT_ID[0]} source=$ROOT/tests/ui/assets/wallpaper.svg"
(( ${#OUT_ID[@]} < 2 )) || expect "background ready: display=${OUT_ID[1]} source="
sleep 0.5
shot 1-wallpaper

step pixels
# Scale between logical coordinates and the screenshot (physical on KWin).
png="$dir/1-wallpaper.png"
if [[ -f "$png" ]]; then
    width=$(magick identify -format '%w' "$png")
    total=0; for w in "${OUT_W[@]}"; do (( total += w )); done
    scale=$(awk -v a="$width" -v b="$total" 'BEGIN { printf "%.4f", a / b }')
    pixel() { magick "$png" -format "%[hex:p{$(awk -v s="$scale" -v x="$1" 'BEGIN{printf "%d", x*s}'),$(awk -v s="$scale" -v y="$2" 'BEGIN{printf "%d", y*s}')}]" info:; }
    # Below the panel, away from the middle stripe.
    got=$(pixel $(( OUT_X[0] + 40 )) $(( OUT_H[0] - 40 )))
    [[ "${got:0:6}" == B0306F ]] || fail "wallpaper pixel is $got, want B0306F"
else
    fail "no screenshot"
fi
