# zee's look for Plasma (plasma/theme): generated from `zee export-theme`,
# installed into the nested session's throwaway data dir, and picked as KWin's
# decoration there. Screenshots show the title bars, focused and unfocused.
requires kwin

# A property of the window titled $1, from KWin's getWindowInfo.
window_info() {
    local id
    id=$(busctl --user --json=short call org.kde.KWin /WindowsRunner org.kde.krunner1 Match s "$1" |
        grep -o "\"0_{[^}]*}\",\"$1\"" | grep -o '{[^}]*}' | head -1)
    busctl --user --json=short call org.kde.KWin /KWin org.kde.KWin getWindowInfo s "$id" |
        grep -o "\"$2\":{\"type\":\"[a-z]\",\"data\":[^,}]*" | sed 's/.*"data"://'
}

step generate-and-install
"$ZEE" export-theme "$dir/tokens" || fail "export-theme failed"
# The system python: the nested session's throwaway HOME breaks version-manager shims.
/usr/bin/python3 "$ROOT/plasma/theme/generate" "$dir/tokens/tokens.json" "$dir/out" || fail "generate failed"
cp -r "$dir/out/." "$XDG_DATA_HOME/"
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group org.kde.kdecoration2 --key library org.kde.kwin.aurorae
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group org.kde.kdecoration2 --key theme __aurorae__svg__zee
qdbus6 org.kde.KWin /KWin org.kde.KWin.reconfigure >/dev/null
sleep 1

step title-bars
window Unfocused --decorations server --size 480x200
window Focused --decorations server --size 480x200
expect 'focused window: title="Focused"'
# KWin loaded our decoration, not Breeze (its support information names it).
qdbus6 org.kde.KWin /KWin org.kde.KWin.supportInformation >"$dir/support.txt"
grep -q '__aurorae__svg__zee' "$dir/support.txt" || fail "KWin isn't using the zee decoration"
# The window got a title bar (Aurorae sizes it from the theme and the title font).
height=$(window_info Focused height)
(( $(printf "%.0f" "$height") > 200 )) || fail "no title bar: frame height $height"
shot 1-title-bars
