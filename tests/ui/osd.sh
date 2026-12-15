# On-screen displays (plans/0001 §3): zee's volume commands (a fake device:
# script/nested sets ZEE_AUDIO_FAKE, since the nested session would reach the
# real PipeWire) and Plasma's OSD service, as PowerDevil calls it.
osd() { busctl --user call org.kde.plasmashell /org/kde/osdService org.kde.osdService "$@"; }

expect 'serving Plasma.s OSD service as org.kde.plasmashell'

step volume
zee_msg volume-up
expect 'audio: volume=55% muted=false'
expect 'osd: progress icon=AudioOn percent=55'
shot 1-volume
zee_msg volume-down; zee_msg volume-down
expect 'audio: volume=45% muted=false'
zee_msg volume-mute
expect 'audio: volume=45% muted=true'
expect 'osd: progress icon=AudioOff percent=0'
zee_msg volume-mute
expect 'audio: volume=45% muted=false'
zee_msg mic-mute
expect 'osd: text icon=MicMute text="Microphone muted"'
expect 'osd: hidden'

step plasma-osd-service
# PowerDevil 6.8: per display, with its id, label, index and geometry.
osd screenBrightnessChanged issi\(iiii\) 70 display-1 "Built-in" 0 0 0 0 0 || fail "screenBrightnessChanged failed"
expect 'osd: progress icon=Screen percent=70'
shot 2-brightness
osd keyboardBrightnessChanged i 30 || fail "keyboardBrightnessChanged failed"
expect 'osd: progress icon=Keyboard percent=30'
osd showText ss dialog-information "Hello from Plasma" || fail "showText failed"
expect 'osd: text icon=Info text="Hello from Plasma"'
osd hide || fail "hide failed"
expect 'osd: hidden'
