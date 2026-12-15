# zee's lock screen (plasma/session/shell) in KWin's real greeter: installed
# into the nested session's data dir, picked the way a zee session picks it
# (PLASMA_DEFAULT_SHELL), run in the greeter's testing mode. Checks it loads
# and reaches the password prompt. Never types a password: PAM's faillock
# would count a wrong one against the real account. The greeter can't be
# screenshot (KWin hides the screen from capture while it's up); for pictures
# see tests/lockscreen/preview.
requires kwin

step install
shell="$XDG_DATA_HOME/plasma/shells/io.github.paradigmpost.zee"
mkdir -p "$(dirname "$shell")"
cp -r "$ROOT/plasma/session/shell" "$shell"
"$ZEE" export-theme "$shell/contents/lockscreen/theme" || fail "export-theme failed"

step greeter-loads-zee-lockscreen
QT_FORCE_STDERR_LOGGING=1 PLASMA_DEFAULT_SHELL=io.github.paradigmpost.zee \
    /usr/lib/kscreenlocker_greet --testing >"$dir/greeter.out" 2>"$dir/greeter.err" &
greeter=$!
for _ in $(seq 50); do
    grep -q 'zee-lockscreen: prompt' "$dir/greeter.err" && break
    sleep 0.2
done
kill $greeter 2>/dev/null; wait $greeter 2>/dev/null
grep -q 'zee-lockscreen: ready' "$dir/greeter.err" || fail "the greeter didn't load zee's lock screen"
grep -q 'zee-lockscreen: prompt' "$dir/greeter.err" || fail "no password prompt from PAM"
if grep -E 'falling back|LockScreen(Ui)?\.qml:[0-9]+' "$dir/greeter.err"; then
    fail "QML errors or warnings in zee's lock screen"
fi

# The same QML as an ordinary window, with stand-ins for the greeter
# (tests/lockscreen/Preview.qml): on the GPU, unlike the offscreen preview, so
# the blurred wallpaper shows. One PNG per state.
step preview-on-gpu
mkdir -p "$dir/preview"
# Preview.qml imports "lockscreen" from its own directory.
cp -r "$shell/contents/lockscreen" "$dir/lockscreen"
cp "$ROOT/tests/lockscreen/Preview.qml" "$dir/"
img=$(find /usr/share/wallpapers -path '*/contents/images/*' -name '*.png' 2>/dev/null | sort | head -1)
if [[ -n "$img" ]]; then cp "$img" "$dir/wallpaper.png"; fi
QT_QPA_PLATFORM=wayland QT_FORCE_STDERR_LOGGING=1 \
    timeout 30 /usr/lib/qt6/bin/qml "$dir/Preview.qml" -- "$dir/preview" >"$dir/preview.log" 2>&1 ||
    fail "preview failed: $(tail -3 "$dir/preview.log")"
[[ -f "$dir/preview/6-wallpaper.png" ]] || fail "no preview images"
grep -E 'LockScreen(Ui)?\.qml:[0-9]+' "$dir/preview.log" && fail "QML warnings in the preview"
true
