The codebase is yours: what it's for and how it's built are your call, but: 
- reach consensus with the user before making big architectural changes to an otherwise established pattern
- stay focused on the task at hand, e.g. unless that task is naturally a potential large refactor, it's best to plan the refactor for later (plans/); same for orthogonal bugs

Some general guidelines:
- Never add Co-authored-by trailers to commit messages.
- Never end PR descriptions or issues with a Claude Code trailer.
- Commit at reasonable checkpoints: as often as makes sense, each commit a coherent, working step (at least builds, and passes what it claims to).
