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

step gtk-window-controls
close_window Unfocused
close_window Focused
# GTK apps that draw their own title bar take the buttons from the icon theme.
# In a real session kde-gtk-config writes these from Plasma's settings: to
# gsettings, which GTK reads through the settings portal, and to settings.ini,
# for when there is no portal. (Both are the nested session's throwaway ones.)
gsettings set org.gnome.desktop.interface icon-theme Zee
gsettings set org.gnome.desktop.wm.preferences button-layout icon:minimize,maximize,close
for v in 3.0 4.0; do
    mkdir -p "$XDG_CONFIG_HOME/gtk-$v"
    printf '[Settings]\ngtk-icon-theme-name=Zee\ngtk-decoration-layout=icon:minimize,maximize,close\ngtk-application-prefer-dark-theme=true\n' \
        >"$XDG_CONFIG_HOME/gtk-$v/settings.ini"
done
# One at a time, so each screenshot shows one toolkit's title bar.
GDK_BACKEND=wayland "$ROOT/tests/ui/gtk-window" 3 GTK3 >"$dir/gtk3.txt" 2>"$dir/gtk3.log" &
gtk3=$!
expect 'focused window: title="GTK3"'
sleep 1
shot 2-gtk3
GDK_BACKEND=wayland "$ROOT/tests/ui/gtk-window" 4 Adwaita >"$dir/gtk4.txt" 2>"$dir/gtk4.log" &
gtk4=$!
expect 'focused window: title="Adwaita"'
sleep 1
shot 3-libadwaita
kill $gtk3 $gtk4
for toolkit in gtk3 gtk4; do
    for name in minimize maximize restore close; do
        grep -q "^icon window-$name-symbolic $XDG_DATA_HOME/icons/Zee/" "$dir/$toolkit.txt" ||
            fail "$toolkit: window-$name-symbolic isn't Zee's: $(grep "$name" "$dir/$toolkit.txt")"
    done
done
