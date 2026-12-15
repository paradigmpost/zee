// Run once by `zee-session-kwin restore`, right after zee-kwin.js is unloaded,
// e.g. when zee is stopped in the middle of a session.
//
// zee-kwin.js took the frame off fully maximized windows. Once it's unloaded,
// nothing gives the frame back on un-maximize, so give it back now. KWin has
// no hook for a script being unloaded, so zee-kwin.js's list of the windows it
// changed is gone. This uses the same rule instead: every fully maximized,
// borderless normal window. A window someone made borderless on purpose while
// maximized gets its title bar back too; that's rare, and harmless. So does
// the flag of a window that draws its own title bar, where it has no effect.
// At logout this runs while windows are closing, and does nothing that lasts.
const MAXIMIZE_FULL = 3;
workspace.windowList().forEach(function (window) {
    if (window.normalWindow && window.maximizeMode === MAXIMIZE_FULL && window.noBorder) {
        window.noBorder = false;
    }
});
