// zee's KWin extension: a KWin script loaded at runtime by zee-session-kwin, in
// zee sessions only (plans/0000 Phase 1, plans/0003). Normal Plasma never loads
// it, so neither its behavior nor its settings reach a normal login.
//
// Settings live in this script's own kwinrc section, [Script-zee-kwin]:
//   hideMaximizedTitleBars   (default true)

// Shortcuts. zee grabs no keys itself (plans/0000 §4): KWin's global shortcuts
// call zee's commands over D-Bus, as `zee msg <command>` does.
function run(command) {
    callDBus("io.github.paradigmpost.Zee", "/io/github/paradigmpost/Zee",
             "io.github.paradigmpost.Zee1", "Run", command);
}
registerShortcut("zee-launcher", "zee: Launcher", "Meta+Space", function () { run("launcher"); });
// No default keys: zee-session-kwin moves Alt+Tab here from KWin's own
// switcher for the length of the session.
registerShortcut("zee-switcher-next", "zee: Next window", "", function () { run("switcher-next"); });
registerShortcut("zee-switcher-previous", "zee: Previous window", "", function () { run("switcher-previous"); });
// Volume keys (plans/0001 §3): also no default keys. They belong to Plasma's
// audio applet (kglobalaccel component "kmix"), which runs inside plasmashell,
// so a zee session has none; zee-session-kwin moves them here meanwhile.
registerShortcut("zee-volume-up", "zee: Volume up", "", function () { run("volume-up"); });
registerShortcut("zee-volume-down", "zee: Volume down", "", function () { run("volume-down"); });
registerShortcut("zee-volume-mute", "zee: Mute", "", function () { run("volume-mute"); });
registerShortcut("zee-mic-mute", "zee: Mute microphone", "", function () { run("mic-mute"); });

// Title bars (plans/0003 §1): a fully maximized window loses KWin's title bar
// and frame, and gets them back when it's un-maximized. zee's panel already
// shows the focused window's title. Half-screen tiling and maximizing in one
// direction keep the title bar. Windows that draw their own title bar are left
// alone: KWin's noBorder flag has no visible effect on them, but it would
// still be set and reported, so they're told apart by their frame instead.
const MAXIMIZE_FULL = 3;
const hideMaximizedTitleBars = String(readConfig("hideMaximizedTitleBars", true)) !== "false";
// Windows whose frame this script removed, by internalId: only those get it
// back, so a window someone made borderless on purpose stays that way.
const unframed = {};

// Whether KWin draws a title bar for the window: its frame (with KWin's
// decoration) is then taller than the app's own area.
function hasKWinTitleBar(window) {
    return window.frameGeometry.height > window.clientGeometry.height + 0.5;
}

function updateFrame(window) {
    const id = window.internalId.toString();
    if (window.maximizeMode === MAXIMIZE_FULL) {
        if (!unframed[id] && !window.noBorder && hasKWinTitleBar(window)) {
            window.noBorder = true;
            unframed[id] = true;
        }
    } else if (unframed[id]) {
        delete unframed[id];
        window.noBorder = false;
    }
}

function watch(window) {
    if (!window.normalWindow) {
        return;
    }
    window.maximizedChanged.connect(function () { updateFrame(window); });
    updateFrame(window);
}

if (hideMaximizedTitleBars) {
    workspace.windowList().forEach(watch);
    workspace.windowAdded.connect(watch);
    workspace.windowRemoved.connect(function (window) {
        delete unframed[window.internalId.toString()];
    });
}
