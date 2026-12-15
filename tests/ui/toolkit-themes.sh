# zee's look for other toolkits (themes/): generated from `zee export-theme`,
# installed into the nested session's throwaway data and config dirs, and the
# decoration picked as KWin's there. Screenshots show the title bars, focused and unfocused.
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
/usr/bin/python3 "$ROOT/themes/generate" "$dir/tokens/tokens.json" "$dir/out" || fail "generate failed"
cp -r "$dir/out/data/." "$XDG_DATA_HOME/"
# GTK's part, as script/install-toolkit-themes adds it: next to an existing
# gtk.css as kde-gtk-config leaves it (no final newline).
cp -r "$dir/out/config/." "$XDG_CONFIG_HOME/"
for v in 3.0 4.0; do printf "@import 'colors.css';\n@import 'zee.css';\n" >"$XDG_CONFIG_HOME/gtk-$v/gtk.css"; done
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group org.kde.kdecoration2 --key library org.kde.kwin.aurorae
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group org.kde.kdecoration2 --key theme __aurorae__svg__zee
# As the Global Theme sets it: Aurorae clamps the theme's 1 px borders to at
# least 4 px at the default (Normal) border size.
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group org.kde.kdecoration2 --key BorderSizeAuto false
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group org.kde.kdecoration2 --key BorderSize Tiny
qdbus6 org.kde.KWin /KWin org.kde.KWin.reconfigure >/dev/null
sleep 1

step title-bars
window Unfocused --decorations server --size 480x200
window Focused --decorations server --size 480x200
expect 'focused window: title="Focused"'
# KWin loaded our decoration, not Breeze (its support information names it).
qdbus6 org.kde.KWin /KWin org.kde.KWin.supportInformation >"$dir/support.txt"
grep -q '__aurorae__svg__zee' "$dir/support.txt" || fail "KWin isn't using the zee decoration"
# 480×200 of content, a 32 px title bar (the panel's height) and 1 px borders.
width=$(printf "%.0f" "$(window_info Focused width)")
height=$(printf "%.0f" "$(window_info Focused height)")
[[ "${width}x${height}" == 482x233 ]] || fail "expected a 482x233 frame, got ${width}x${height}"
shot 1-title-bars

step button-states
# Button centers: the bar's right edge, less the 1 px border and TitleEdgeRight
# (4), then 28 px buttons 2 px apart; vertically the bar's middle.
x=$(printf "%.0f" "$(window_info Focused x)"); y=$(printf "%.0f" "$(window_info Focused y)")
right=$(( x + width - 1 - 4 )); mid=$(( y + 16 ))
close_x=$(( right - 14 )); max_x=$(( right - 28 - 2 - 14 )); min_x=$(( right - 2 * (28 + 2) - 14 ))
input move $close_x $mid sleep 400
shot 2-hover-close
input move $max_x $mid sleep 400
shot 3-hover-maximize
# Hold minimize down for the pressed look, then let go: the window minimizes.
# The screenshot runs inside the same zee-dev-input: its pointer releases
# everything when it exits, so a separate `shot` would catch the minimize.
# (Releasing elsewhere doesn't cancel with this virtual pointer, so press a
# window that may go.)
input move $min_x $mid sleep 200 down sleep 300 \
    exec "spectacle -b -n -f -o '$dir/4-pressed-minimize.png' >/dev/null 2>&1" up sleep 500
[[ -s "$dir/4-pressed-minimize.png" ]] || fail "screenshot 4-pressed-minimize failed"
[[ "$(window_info Focused minimized)" == true ]] || fail "the minimize button didn't minimize"

step gtk-window-controls
close_window Unfocused
close_window Focused
# GTK apps that draw their own title bar take the buttons from the icon theme.
# In a real session kde-gtk-config writes these from Plasma's settings: to
# gsettings, which GTK reads through the settings portal, and to settings.ini,
# for when there is no portal. (Both are the nested session's throwaway ones.)
gsettings set org.gnome.desktop.interface icon-theme Zee
gsettings set org.gnome.desktop.wm.preferences button-layout icon:minimize,maximize,close
# GTK 3 as recommended when it's installed (adw-gtk-theme, optional): the
# theme that takes zee's colors. Else GTK 3's built-in Adwaita.
gtk3_theme=
if [[ -d /usr/share/themes/adw-gtk3-dark ]]; then
    gtk3_theme=adw-gtk3-dark
    gsettings set org.gnome.desktop.interface gtk-theme "$gtk3_theme"
fi
for v in 3.0 4.0; do
    mkdir -p "$XDG_CONFIG_HOME/gtk-$v"
    printf '[Settings]\ngtk-icon-theme-name=Zee\ngtk-decoration-layout=icon:minimize,maximize,close\ngtk-application-prefer-dark-theme=true\n' \
        >"$XDG_CONFIG_HOME/gtk-$v/settings.ini"
    [[ -n "$gtk3_theme" ]] && echo "gtk-theme-name=$gtk3_theme" >>"$XDG_CONFIG_HOME/gtk-$v/settings.ini"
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
background=$(sed -n 's/^@define-color window_bg_color \(#[0-9a-f]*\);$/\1/p' "$XDG_CONFIG_HOME/gtk-4.0/zee.css")
for toolkit in gtk3 gtk4; do
    grep -qx "color window_bg_color $background" "$dir/$toolkit.txt" ||
        fail "$toolkit: zee's GTK colors didn't load: $(grep '^color' "$dir/$toolkit.txt")"
    for name in minimize maximize restore close; do
        grep -q "^icon window-$name-symbolic $XDG_DATA_HOME/icons/Zee/" "$dir/$toolkit.txt" ||
            fail "$toolkit: window-$name-symbolic isn't Zee's: $(grep "$name" "$dir/$toolkit.txt")"
    done
done
