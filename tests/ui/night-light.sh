# Night Light from Quick Settings, through the compositor backend.
# KWin: its own Night Light (state over D-Bus, switched via kwinrc NightColor/Active).
# Nested niri: no wlr-gamma-control (winit backend), so it must read as unavailable.
gear() { echo $(( OUT_X[$1] + OUT_W[$1] - 18 )); }
night_light_row=70          # first row of the menu, below the header

if [[ $COMPOSITOR == niri ]]; then
    expect 'night light: available=false on=false'
    step disabled-entry-does-nothing
    click $(gear 0) 16
    click $(( $(gear 0) - 100 )) $night_light_row
    reject 'night light: '
    reject 'SetNightLight.*failed'
    exit $failed
fi

# Night Light's default mode follows sunset and sunrise, so in daylight it
# targets the day temperature (6500K): pin it to "always on" (as System
# Settings writes it), so the target is the night one at any hour.
kwriteconfig6 --file "$XDG_CONFIG_HOME/kwinrc" --group NightColor --key Mode Constant
qdbus6 org.kde.KWin /KWin org.kde.KWin.reconfigure >/dev/null

expect 'night light: available=true on=false'

step on-from-first-output
click $(gear 0) 16
click $(( $(gear 0) - 100 )) $night_light_row
expect 'night light: available=true on=true active=true target=4500K'
grep -q '^Active=true' "$XDG_CONFIG_HOME/kwinrc" || fail "kwinrc NightColor/Active not set in the nested config"
shot 1-on

step off-from-last-output
# State is the compositor's, shared by every panel: the last output's menu
# shows it on, so toggling there switches it off.
last=$(( ${#OUT_ID[@]} - 1 ))
click $(gear $last) 16
click $(( $(gear $last) - 100 )) $night_light_row
expect 'night light: available=true on=false'
