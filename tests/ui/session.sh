# Session integration (session/): the KWin script that zee sessions load for
# global shortcuts. The nested KWin has no global shortcuts (kglobalaccel), so
# this checks that the script loads and that its D-Bus call reaches zee; the
# shortcut swap itself (zee-session-shortcuts) needs a real Plasma session.
requires kwin

step kwin-script-calls-zee
script="$dir/zee-shortcuts-test.js"
{ cat "$ROOT/session/zee-shortcuts.js"; echo 'run("ping");'; } >"$script"
id=$(qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript "$script" zee-shortcuts-test)
[[ "$id" =~ ^[0-9]+$ ]] || fail "loadScript returned '$id'"
qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.start >/dev/null
expect 'command: ping'
