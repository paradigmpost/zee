// KWin script, loaded at runtime by zee-session-shortcuts in zee sessions only.
// zee grabs no keys itself (plans/0000 §4): KWin's global shortcuts call zee's
// commands over D-Bus, as `zee msg <command>` does.
function run(command) {
    callDBus("io.github.paradigmpost.Zee", "/io/github/paradigmpost/Zee",
             "io.github.paradigmpost.Zee1", "Run", command);
}
registerShortcut("zee-launcher", "zee: Launcher", "Meta+Space", function () { run("launcher"); });
// No default keys: zee-session-shortcuts moves Alt+Tab here from KWin's own
// switcher for the length of the session.
registerShortcut("zee-switcher-next", "zee: Next window", "", function () { run("switcher-next"); });
registerShortcut("zee-switcher-previous", "zee: Previous window", "", function () { run("switcher-previous"); });
