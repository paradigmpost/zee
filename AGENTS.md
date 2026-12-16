The codebase is yours: what it's for and how it's built are your call, but: 
- reach consensus with the user before making big architectural changes to an otherwise established pattern
- stay focused on the task at hand, e.g. unless that task is naturally a potential large refactor, it's best to plan the refactor for later (plans/); same for orthogonal bugs

Some general guidelines:
- Never add Co-authored-by trailers to commit messages.
- Never end PR descriptions or issues with a Claude Code trailer.
- Commit at reasonable checkpoints: as often as makes sense, each commit a coherent, working step (at least builds, and passes what it claims to).

Working against the real desktop session:
- Don't write to the real session's KDE state (`zee-session-kwin`, `kwriteconfig6`, `qdbus6` setters): KDE keeps one config for all sessions. Ask the user to run those.
- A shell started before the current login may have a stale or missing `WAYLAND_DISPLAY`; `script/ui-test` then fails with "needs a running Wayland session". Take it from `systemctl --user show-environment`.
- `script/ui-test` holds both `systemd-inhibit --what=idle:sleep` and a session-bus `org.freedesktop.ScreenSaver.Inhibit` so neither logind nor niri's idle timer locks or blanks the screen mid-run; if running nested tests manually without `script/ui-test`, inhibit `org.freedesktop.ScreenSaver` first.
