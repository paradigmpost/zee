# 0000 — GPUI Shell (`zee`)

Status: **Done** (2026-12-15). Phases 0–3 are built, and "Plasma (zee)" works on a real login. Everything left lives in the follow-on plans.
Written: 2026-12-14
Follow-on plans:
- [`0001`](0001-lock-osd-polish.md) lock screen/OSDs/desktop/polish (next),
- [`0003`](0003-title-bars.md) title bars: hidden when maximized, then a Zed look for KWin and GTK,
- [`0005`](0005-standalone-sessions.md) logins without Plasma, [`0006`](0006-shell-surfaces-in-window-search.md) window search, [`0007`](0007-theme-sync.md) theme sync,
- [`0100`](0100-system-tray.md) tray,
- [`0110`](0110-upstreaming.md) upstreaming,
- [`0140`](0140-shell-leftovers.md) small leftovers (activation tokens, closing windows, CI, accessibility),
- [`0150`](0150-sddm-theme.md) SDDM login screen theme,
- [`0200`](0200-extra-tray-applets.md) more applets,
- [`0250`](0250-packaging.md) packaging,
- [`0300`](0300-notifications.md) notifications,
- [`0400`](0400-kwin-qml-alt-tab.md) QML Alt-Tab (unaccepted),
- [`0500`](0500-settings.md) settings,
- [`0600`](0600-popover-sizing.md) popover sizing,
- [`0700`](0700-multi-monitor.md) several monitors on real hardware,
- [`0800`](0800-overview-animations.md) overview/animations (not planned for now)

## 1. What we're building

A Wayland desktop shell (panel, launcher, notifications, lock screen, OSDs) built with **GPUI**, styled to look like **Zed**.

- **First target compositor: KWin** (Plasma 6). We replace `plasmashell` and keep KWin.
- **Second target: niri.** It isn't built yet, but it must stay reachable. Every design decision is checked against it (see §4).
- **Deferred:** the overview / Exposé / Activities-style window spread and custom window animations (`0800`).

## 2. Non-goals (for now)

- Writing or forking a compositor.
- Diverging from Zed or GPUI. We keep thin forks (`paradigmpost/zed`, `paradigmpost/gpui`, branch `zee-trunk`, §3.1) only to carry patches upstream lacks, and send every patch upstream. No copying their code into zee.
- Overview, Exposé, or anything that moves, scales or animates *real* windows.
- Matching Plasma feature-for-feature (widgets/plasmoids, activities, KRunner plugins).
- Using GPUI Kit's styled layer (`gpui-component`). It has a shadcn look, not a Zed look.

## 3. Architecture

```
┌────────────────────────── shell process (Rust) ──────────────────────────┐
│  UI: GPUI + Zed `ui` / `theme` (pinned git deps)                         │
│      panel · launcher · notifications · OSD · lock screen                │
│                                                                          │
│  Core: shell state (windows, workspaces, outputs, focus) — compositor-   │
│        agnostic data model                                               │
│                                                                          │
│  CompositorBackend trait ──┬── KwinBackend   (first)                     │
│                            └── NiriBackend   (later)                     │
│                                                                          │
│  SystemServices (zbus) — notifications, SNI tray, audio, power, UDisks2, │
│        logind … compositor-agnostic; see §3.5                            │
└──────────────────────────────────────────────────────────────────────────┘
          │ Wayland (layer-shell surfaces via GPUI)
          │ Wayland / D-Bus / IPC (window + workspace data via backend)
          ▼
     KWin  or  niri
```

Repo layout: a Cargo workspace from day one.

| Crate | Role |
|---|---|
| `crates/core` | Compositor-agnostic data model (outputs, toplevels, workspaces) and the `CompositorBackend` trait + capability types |
| `crates/services` | `SystemServices`: D-Bus clients/servers (zbus) |
| `crates/backend-kwin` | `KwinBackend` |
| `crates/backend-niri` | `NiriBackend`: Night Light (gamma) now; windows and workspaces in Phase 3 |
| `crates/shell` | The binary: GPUI surfaces, components, theme glue |

Names are provisional; split further only when a crate gets unwieldy.

### 3.1 UI layer

- **Thin forks, tracking Zed pre-releases.** Decision 2026-12-15 (replaces "pin to stable tags, no forks"). zee depends on our forks as Cargo git dependencies, both on branch **`zee-trunk`**. Cargo.lock pins the exact commits.
  - **`paradigmpost/zed` `zee-trunk`** = a Zed **pre-release** tag (now **`v1.33.0-pre`**) plus the Zed patch stack below, starting with one commit that points its GPUI dependencies (`Cargo.toml` and `Cargo.lock`) at our GPUI fork, branch `zee-trunk`. We use `ui`, `theme`, `menu` (and their small closure: `ui_macros`, `component`, `icons`, `collections`, `syntax_theme`). Other Zed patches go here only if we need one.
  - **`paradigmpost/gpui` `zee-trunk`** = the GPUI rev that Zed tag pins (now `72729192`), plus our patches on top. Because the Zed fork depends on it directly, there's exactly one GPUI and zee needs no `[patch]` for it (which would also make Cargo fetch upstream GPUI on every re-resolve). The Zed fork can also build Zed itself against our patches, which helps when testing them for upstream.
  - **Why pre-releases:** GPUI is moving fast on Linux/Wayland (layer-shell fixes landed days after v1.32), and a pre-release is about a week ahead of stable. That keeps our patch stack small.
  - **Bumping:** rebase GPUI's `zee-trunk` onto the rev the new tag pins (dropping patches that are now upstream) and push; rebase Zed's `zee-trunk` (the GPUI-retarget commit) onto the new tag, redo the `Cargo.lock` retarget against the new GPUI head, and push; re-sync zee's `[patch.crates-io]` from Zed's `Cargo.toml`; `cargo update -p gpui -p ui`; fix breakage. Do it on demand, never mid-feature.
  - **After pushing to the GPUI fork:** the Zed fork's `Cargo.lock` still names the old GPUI commit. That doesn't matter to zee (it resolves `branch = "zee-trunk"` in its own lockfile), but refresh it before building Zed itself from the fork.
  - **Local clones:** `../zed` and `../gpui`, remotes `origin` (our fork) and `upstream`, with `zee-trunk` checked out and set as `origin/HEAD`.
  - **GPUI patch stack** (keep this list current; each one goes upstream):

    | Patch | Status | Fixes |
    |---|---|---|
    | gpui#301 "Preserve requested Wayland layer-shell dimensions" | cherry-picked (merged upstream 2026-12-10, after `72729192`) | Per-axis layer-surface sizes: 0 = compositor decides. Lets the panel request width 0 instead of computing it |
    | "Use xdg-output logical geometry for Wayland displays" | ours, based on zed#58106 (stale, and divides by the scale twice) | Display bounds under fractional scaling and rotated outputs. Unit-tested |
    | "Give popup positioners the window geometry size on resize" | ours | A popup with a client inset (shadow margin) grew by twice the inset on every resize. Unit-tested |
    | "Add PlatformDisplay::name" | ours | Exposes the `wl_output` name (connector, e.g. `DP-1`), so a panel can match its output to the compositor's per-output workspaces (niri) |
    | "Add Window::set_keyboard_interactivity" | ours | Changes a layer surface's keyboard mode after creation. niri only gives a grabbing popup the keyboard if its parent can take focus, so the panel asks for it while a popover is open |
    | "Apply popup resizes requested before the first configure" | ours | GPUI lays a window out before the first configure; a content-sized popup's resize from that pass was dropped, so on niri popups kept their initial size |

    **Zed patch stack** (same rule):

    | Patch | Status | Fixes |
    |---|---|---|
    | "Use paradigmpost/gpui zee-trunk for GPUI" | ours, fork plumbing; never upstream | One GPUI without a `[patch]` in zee |
    | "ui: Add ContextMenu::max_height" | ours | The menu caps itself at 75% of its *window*; in a popup sized to the menu that feeds back and shrinks it to a sliver |

  - Toolchain: Zed's `rust-toolchain.toml` channel for the tag (`1.100.0` at v1.33.0-pre).
  - **Mirrored `[patch.crates-io]`.** Cargo only applies `[patch]` from the top-level workspace, so Zed's patches don't reach us; we repeat the ones in our Linux dependency tree at Zed's revs:

    | Crate | Source | Why Zed patches it |
    |---|---|---|
    | `calloop` | `zed-industries/calloop` fork | The event loop under GPUI's Linux backend; Zed carries fixes in its fork |
    | `async-process` | `zed-industries/async-process` fork | Zed's fork of the process-spawning crate in GPUI's tree |
    | `khronos-egl` | `zed-industries/khronos-egl` fork | Avoids a panic when a failed EGL call reports `EGL_SUCCESS` (khronos-egl#37) |

    Not mirrored: `livekit`, `webrtc-sys`, `tree-sitter-language`, `notify`, `windows-capture` (not in our tree), and `async-task` (patched until v1.32, dropped by Zed at v1.33.0-pre). On each bump, diff against Zed's list; `cargo tree -i <crate>` shows whether we use a crate.
  - Zed's workspace sets `publish = false`, so none of these crates are on crates.io. A git dependency is the supported way to use them.
  - Cost: Zed's internal crates have **no semver and no API promises**. The first fetch of each fork clones the whole Zed repo (~570 MB).
- **Integration points we implement (no Zed code copied):**
  - `theme::ThemeSettingsProvider`: UI font, buffer font, font sizes, `UiDensity`. Register it with `theme::set_theme_settings_provider`.
  - Theme: `theme` ships a built-in **"Zed Default"** theme in code (`fallback_themes.rs`), so components render without any JSON. Loading One Dark/Light or another theme JSON is optional. Theme JSONs have their own licenses (Zed's `assets/themes/LICENSES`).
  - **Icons:** `ui::Icon` asks the app's GPUI `AssetSource` for `icons/<name>.svg`; Zed keeps those SVGs in its `assets/icons`, not in any crate. **Decided 2026-12-15:** no copied files. zee's `AssetSource` serves them from the **`lucide-static-svg`** crate (official Lucide releases, MIT/ISC, compiled in), through an explicit `IconName` → Lucide table in `crates/shell/src/icons.rs`. Both sides are enums, so renames fail the build; an unmapped icon logs once and renders empty. Zed's own non-Lucide icons (logos, AI providers) aren't available, which a shell doesn't need.
  - **Fonts: decided 2026-12-15:** system packages, not bundled (`ttf-ibm-plex`, `ttf-lilex`; `SYS_DEPS.md`). Zed's `.ZedSans`/`.ZedMono` names resolve to them. IBM Plex Sans reads poorly at large sizes; revisit the choice of font (and the sizes) in Phase 3 polish.
- Components read tokens as `cx.theme().colors().<token>` (about 143 tokens). Spacing comes from `DynamicSpacing::BaseXX`, and layering from `ElevationIndex`. Build new shell components on the same tokens so they match.
- **License: `ui`, `theme` and friends are GPL-3.0-or-later.** Linking them makes the shell GPL. **Decided: our code is GPL-3.0-or-later** (see §3.4).
- **Write one theme-export step early:** Zed theme JSON → a flat token file. Later, QML (a KWin overview effect) or niri config (border/focus-ring colors) can consume it, so non-GPUI parts can match.

### 3.2 Surfaces

Every shell surface is a **wlr-layer-shell** surface, which GPUI supports upstream (`WindowKind::LayerShell`; see `crates/gpui/examples/layer_shell.rs`). Both KWin and niri support layer-shell. This is the main reason the plan stays portable.

| Surface | Layer | Notes |
|---|---|---|
| Panel / bar | top, exclusive zone | One per output |
| Launcher | overlay, exclusive keyboard | Fuzzy search, Zed command-palette style |
| Notifications | overlay | Also the org.freedesktop.Notifications D-Bus server |
| OSD (volume, brightness) | overlay | |
| Panel popovers (quick settings, tray menus, calendar) | overlay, on-demand keyboard | Anchored under a panel icon on the correct output. See §3.6 |
| Lock screen | — | **KWin:** a QML `kscreenlocker` greeter themed from the token export (not GPUI; see `0001`). **niri:** GPUI on `ext-session-lock-v1`, which GPUI doesn't support yet: patch GPUI. |
| Wallpaper (optional) | background | |

### 3.3 Compositor data (backend trait)

The shell core talks only to a `CompositorBackend` trait. Minimum surface area:

- outputs: list, add/remove, scale
- toplevels: list, title, app_id, focused, output, workspace; activate, close (close isn't built yet: `0140`)
- workspaces: list per output, active; activate
- events: a stream of the changes above

**Do not put compositor-specific concepts into the trait** (plasma activities, niri columns). Where only one compositor has a concept, it's an optional capability that the UI checks for, not a required method.

Use protocols both compositors share when possible; use a compositor-specific API only inside its backend:

| Need | Preferred (shared) | KWin fallback | niri fallback |
|---|---|---|---|
| Layer surfaces | wlr-layer-shell | — | — |
| Window list | ext-foreign-toplevel-list / wlr-foreign-toplevel-management | org_kde_plasma_window_management | niri IPC event stream |
| Workspaces | ext-workspace-v1 | plasma virtual-desktop protocol / D-Bus | niri IPC |
| Lock | ext-session-lock-v1 | — | — |
| Idle | ext-idle-notify-v1 | — | — |
| Window thumbnails | (deferred, `0800`) | KDE screencast + PipeWire | — |

**Verified 2026-12-14 (Phase 0).** Globals advertised to an ordinary, unsandboxed client (`wl-paste`) on KWin 6.8.3 (the live session) and niri 26.04 (nested, winit backend):

| Protocol | KWin 6.8.3 | niri 26.04 | Consequence |
|---|---|---|---|
| `zwlr_layer_shell_v1` | ✅ v5 | ✅ v5 | Surfaces are portable, as planned |
| `ext_foreign_toplevel_list_v1` | ❌ | ✅ | No shared window list. KWin: `org_kde_plasma_window_management` (✅ v21) |
| `zwlr_foreign_toplevel_manager_v1` | ❌ | ✅ v3 | (same) |
| `ext_workspace_manager_v1` | ❌ | ✅ | No shared workspaces. KWin: `org_kde_plasma_virtual_desktop_management` (✅ v4) |
| `ext_session_lock_manager_v1` | ❌ | ✅ | No GPUI lock screen on KWin: QML greeter instead (`0001`) |
| `ext_idle_notifier_v1` | ✅ v2 | ✅ v2 | Shared |
| `zwp_idle_inhibit_manager_v1` | ✅ | ✅ | Shared (layer-surface behavior still to test; 0100 §2.8) |
| `ext_data_control_manager_v1` | ✅ | ✅ | **Clipboard history is portable** (0100 §2.2) |
| `zwlr_data_control_manager_v1` | ❌ | ✅ v2 | Use the `ext_` one |
| `zwlr_gamma_control_manager_v1` | ❌ | ❌ when nested | ⚠ Check niri on a TTY session; the winit backend likely lacks gamma. KWin: Night Light D-Bus |
| `zwlr_output_manager_v1` | ❌ | ✅ v4 | KWin: `kde_output_management_v2` / `kde_output_device_registry_v2` |
| `zwlr_screencopy_manager_v1` | ❌ | ✅ v3 | KWin: `zkde_screencast_unstable_v1` (✅, advertised) |
| `xdg_activation_v1` | ✅ | ✅ | Shared (focus-stealing tokens for launched apps) |
| `wp_fractional_scale_manager_v1` | ✅ | ✅ | Shared |

So in practice the window list and workspaces go through `org_kde_plasma_*` in `KwinBackend` and `ext-*` (or niri IPC) in `NiriBackend`. The trait design in this section is unchanged.

KWin's restricted-interface question: KWin 6.8 advertises privileged globals (`org_kde_plasma_window_management`, `org_kde_kwin_fake_input`, `zkde_screencast_unstable_v1`) to an unsandboxed client without any desktop-file declaration. The restriction seems to apply only to sandboxed clients (`wp_security_context_manager_v1`). ⚠ Still confirm that **binding** them works from zee, not just that they're advertised.

Also of note on KWin: `kde_external_brightness_v1` (external-monitor brightness through KWin, relevant to 0100 §2.4), `kde_lockscreen_overlay_v1` (show a surface above the lock screen), `kde_screen_edge_manager_v1`, and `org_kde_kwin_dpms_manager`.

Window and workspace data can use a **second Wayland connection** (`smithay-client-toolkit` / `wayland-client`), separate from GPUI's. Only the niri lock screen needs changes inside GPUI.

**Optional capabilities** are part of the trait design from the start, not bolted on later. The first known users come from the tray plan: Night Light (KWin D-Bus vs. `wlr-gamma-control` on niri), "open display settings", and applying app color schemes. See `0100-system-tray.md`.

### 3.4 Licensing

**Decided: GPL-3.0-or-later**, matching Zed (Zed's `ui`/`theme` are GPL-3.0-or-later; GPUI is Apache-2.0, which is compatible). Follow Zed's layout:

- `LICENSE-GPL` (full GPLv3 text) at the repo root.
- Each crate has a `LICENSE-GPL` symlink to the root copy, and `license = "GPL-3.0-or-later"` in its `Cargo.toml` (set once in `[workspace.package]`, inherited with `license.workspace = true`). Set `publish = false`.
- A **Licensing** section in `README.md`, modeled on Zed's: the license statement, then how third-party license compliance works and what to do when the check fails.
- **`cargo-about`** for third-party notices. Keep an allow-list of accepted SPDX licenses plus per-crate clarifications in `script/licenses/zee-licenses.toml`, and a template that generates the notices file. Run it in CI so a dependency with an unaccepted or unknown license fails the build. There's no CI yet: `0140`.
- Assets that aren't code (icons, theme JSONs) keep their own licenses. Record them next to the asset (as Zed does with `assets/themes/LICENSES`) and in the README.

### 3.5 System services

Most shell features talk to D-Bus services, not to the compositor: notifications, the SNI tray, audio, power, UDisks2, logind. They belong in a **`SystemServices` layer** (`crates/services`), separate from `CompositorBackend`, and are compositor-agnostic.

- Use **`zbus`** for every D-Bus client and server. Decide in Phase 1 how its async runtime connects to GPUI's executor. The likely answer: zbus on its own thread or executor, with channels into GPUI entities.
- Each service is an entity that holds its state. The panel, popovers and OSDs all read the same entity. No surface keeps its own copy of service state.

### 3.6 Panel popovers

Quick settings, every tray item, dbusmenu menus and the calendar all open a popover anchored to a panel icon. Requirements:

- position it under the icon, on the correct output;
- dismiss on outside click and Esc. Layer-shell has no pointer grab. The options are an `xdg_popup` parented to the panel's layer surface (if GPUI supports it), or a transparent full-output layer surface that catches the click;
- `OnDemand` keyboard focus.

**This is the biggest unknown in the UI layer, so Phase 0 tests it.**

### 3.7 Development & test environment

Your real session is KWin Wayland (`wayland-1`) with XWayland on `:0`. The GPU can't drive a real X11 session.

- **`:99` is `Xvfb`.** It's a virtual X server that draws into ordinary memory on the CPU and never touches the GPU. That's why it works. It's **not** a useful target for the shell:
  - X11 has no layer-shell, so it can't test our surfaces;
  - GPUI draws with Vulkan, and the only Vulkan drivers installed are Intel's. The CPU-only driver (lavapipe, `vulkan-swrast`) isn't installed, so a GPUI app on `:99` won't render.
- **Main approach: nested compositors** running as windows inside the real session, each with its own D-Bus session so they don't clash with the real KWin's bus names:

  `script/nested kwin [--outputs N] [--size WxH]` / `script/nested niri [--config FILE]` (niri's winit backend opens as a window in the session).
  ⚠ **Each nested session gets its own throwaway `HOME` and XDG dirs** (`target/nested-home/`). Without that, nested KWin and the daemons it starts **write to the real `~/.config`**. On 2026-12-15 this added virtual desktops to `kwinrc`, virtual outputs to `kwinoutputconfig.json`, Spectacle's last-save location and recent files. Never run a nested compositor outside `script/nested`.
- **Screenshots (solved in Phase 0):** inside a nested session, run the capture tool as a child of that session, so it talks to the nested compositor's D-Bus/socket:
  - KWin: `spectacle -b -n -f -o out.png` captures every nested output in one image. KWin authorizes Spectacle for its screenshot API.
  - niri: `niri msg action screenshot-screen`, with `screenshot-path` set in a throwaway `-c` config.
- **Input (solved in Phase 0):** `zee-dev-input` (`crates/dev-input`) clicks, moves and presses keys from scripts. KWin: `org_kde_kwin_fake_input` (pointer + keys). niri: `zwlr_virtual_pointer_v1` and `zwp_virtual_keyboard_v1` (US keymap). Limits of niri 26.04's virtual keyboard (older smithay): keys don't reach a panel popup, and a held virtual modifier isn't seen by a surface focused later (Alt-Tab's held-Alt steps); those steps are KWin-only. With screenshots, this makes popup and menu behavior testable without a person at the mouse.
- **UI tests (Phase 1):** `script/ui-test [kwin|niri|all] [scenario…]` runs each `tests/ui/<name>.sh` against a fresh zee in a nested session: KWin with 2 outputs at 1280×720, scale 1.25; niri with 1 output at scale 1. Scenarios click and type through `zee-dev-input` and **assert on zee's log** (`expect`/`reject` per `step`). zee logs stable lines for this: `panel ready: display=… x= y= w= h=` and `menu opened/closed: display=…`. The run fails on a missed expectation, a panic, a Wayland protocol error, or zee exiting. Screenshots land in `target/ui-test/<compositor>/<scenario>/` for a person (or agent) to look at; they're at physical size, 1.25× on KWin. The API is in `script/ui-test-driver`'s header (a scenario sets zee's environment with `# zee-env: KEY=VALUE` lines). Run it before committing UI changes.
  - **The real screen must stay unlocked and on.** The nested compositors are windows on the real desktop; when it locks, nested niri gets no frames and stalls. `script/ui-test` holds a logind idle inhibitor while it runs, and skips niri with a message if the session is already locked. For long unattended work, a transient unit keeps the machine awake until logout: `systemd-run --user --unit=zee-keep-awake kde-inhibit --power --screenSaver systemd-inhibit --what=idle:sleep --mode=block sleep infinity` (stop it with `systemctl --user stop zee-keep-awake`).
- **Parallel runs (several worktrees or agents at once) are fine:** each nested KWin gets its own socket (`zee-kwin-<pid>`), niri picks a free `wayland-N`, and each session has its own D-Bus bus and throwaway home. There are no X display numbers involved. Each worktree has its own `target/`, so its first build compiles everything (several minutes); later ones are incremental. Several nested sessions plus builds load the machine, so a timing-sensitive step that fails once should be rerun before you chase it.
- **Headless runs (agent/CI):** `kwin_wayland --virtual` needs no display at all. Not needed so far, since the nested windows work; revisit for CI.
- The Xvfb `:99` fallback isn't needed.
- **Component gallery:** a plain GPUI window (no layer-shell) showing shell components, for fast iteration on styling. It runs on the real session.

## 4. niri-portability guardrail ⚠ (rule for the agent)

**Every feature request gets checked against niri before any work starts.** If a feature is on the red list below, or would need a KWin-only API outside `KwinBackend`, the agent must **stop and tell me** before writing code. It should say:

1. which part is hard or impossible on niri, and why;
2. what a portable version would look like, if one exists;
3. whether it could live behind an optional capability instead.

Then wait for my decision. Don't quietly build it KWin-only.

### Red list: hard or impossible on niri

Background on niri: scrolling-tiling. Windows sit in columns on a horizontal strip that's wider than the screen. Workspaces are per-monitor, stacked vertically and dynamic. There's no plugin system: anything inside the compositor means forking niri. Animations are configured through niri's config (springs, easing, GLSL shaders for window open/close/resize).

- **Anything that animates, moves, scales or transforms real windows** (overview, Exposé, desktop grid, minimize-to-panel animations, wobbly or magic-lamp effects, peeking at the desktop). A shell client can't do this anywhere, and niri has no plugins to do it with.
- **Live window thumbnails** (taskbar hover previews, an alt-tab switcher with previews). There's no portable path yet. Deferred.
- **Minimize / un-minimize** as a feature, including "show desktop". niri has no minimized state in its model.
- **Free placement of windows by the shell**: move or resize to x/y/w/h, snapping, tiling quarters, "arrange windows". niri owns the layout.
- **Fixed, named, or global (all-monitor) virtual desktops**, or a workspace *grid*. niri's workspaces are per-output, dynamic and one-dimensional.
- **Plasma Activities**, or any KWin scripting / KWin effect as a *required* part of a feature.
- **Shell-drawn window decorations / title bars.**
- **Global keyboard shortcuts owned by the shell.** niri binds keys in its own config. Plan for "the compositor calls the shell" (IPC/CLI/D-Bus entry points), not "the shell grabs keys".
- **Per-window always-on-top, keep-below, or "pin to all desktops"** controlled from the shell.
- **Anything that assumes overlapping windows on a fixed-size desktop** (e.g. "click empty desktop to …", desktop icons that act as a target for windows).

### Green list: fine on both

Panels and bars, launcher, notifications, OSDs, system tray (StatusNotifierItem over D-Bus), media controls (MPRIS), network / Bluetooth / audio / power menus (NetworkManager, BlueZ, PipeWire/PulseAudio, UPower over D-Bus), clock and calendar popover, lock screen (per-compositor implementation, see Phase 3), wallpaper, window list *as text/icons*, workspace indicator, theming.

### Gray: OK as an optional capability

A KWin-only nicety is allowed if it's behind a capability flag, degrades cleanly on niri, and the agent has flagged it to me first.

## 5. Phases

**Phase 0: Spike (prove the stack)**
- Scaffold the workspace (§3 layout), licensing (§3.4: `LICENSE-GPL`, README section, `cargo-about` config), and `rust-toolchain.toml` matching Zed's.
- Set up the nested-KWin test loop (§3.7) and solve headless screenshots.
- Run GPUI's `crates/gpui/examples/layer_shell.rs` from the Zed `v1.32.0` checkout inside the nested KWin.
- Add `gpui` + `ui` + `theme` at `v1.32.0` (§3.1) and do a full build. Render a Zed `Button`, `ListItem` and `ContextMenu` in a layer-shell panel with the built-in Zed Default theme.
- **Popover spike (§3.6):** open a popover anchored under a panel button, dismiss on outside click and Esc, with keyboard focus. Record which approach works.
- **Per-output spike:** one layer-shell panel per output, placed on a chosen output, surviving output hotplug (nested KWin can open several outputs).
- Settle the icon source (§3.1). Leave room for freedesktop icon-theme lookup and raw ARGB pixmaps, which the tray needs (`0100-system-tray.md` §3, item 4).
- Run the same binary under niri (nested or on a spare session) as an early portability check.
- Fill in the "⚠ Verify" protocol table in §3.3, including the data-control and idle-inhibit questions from `0100-system-tray.md`.

**Phase 0 results (2026-12-15).** Everything ran on KWin 6.8.3 (nested, 2 outputs at scale 1.25) and niri 26.04 (nested, scale 1). The same binary was used for both, with no code differences.

| Check | KWin | niri |
|---|---|---|
| Full build of `gpui` + `ui` + `theme` at v1.32.0 | ✅ ~3 min cold, ~1–2 s incremental (Arch Rust 1.100.0) | — |
| Layer-shell panel, Zed theme, IBM Plex Sans, Zed icons | ✅ | ✅ |
| One panel per output, on the right output | ✅ | ✅ (one output) |
| Zed `ContextMenu` in a native `xdg_popup` anchored under the panel button | ✅ | ✅ |
| Keyboard navigation in the popup (grab gives focus) | ✅ | the panel takes focus while a popover is open, as niri requires; virtual keys don't reach the popup in nested niri, so **check with a real keyboard** |
| Esc closes | ✅ | not tested |
| Outside click closes (compositor `popup_done`) | ✅ | ✅ |
| Entry click runs its handler and closes | ✅ | ✅ |
| Press on our own panel closes; menu button toggles | ✅ (handled by us) | ✅ |
| Protocol table (§3.3) | ✅ filled in | ✅ filled in |

**GPUI v1.32 issues found**, and where they stand:
1. **Display bounds were wrong under fractional scaling** (mode ÷ integer `wl_output.scale`; a 1280-wide output at 1.25 reported as 800, offset to x=640). Affects your real desktop (DP-7 at 1.25). ✅ **Fixed** by our xdg-output patch on `paradigmpost/gpui` (§3.1); the spike's second-connection workaround is deleted. To upstream.
2. **Layer surfaces couldn't use width 0** ("stretch between anchors": `wp_viewport` protocol error). ✅ **Fixed** by gpui#301 (cherry-picked): the panel now requests width 0 and the compositor sizes it. Verified at 1.25 on KWin and on niri.
3. **Popups had a fixed size** (from `window_bounds`), and the transparent area beyond the menu still took clicks. ✅ **Fixed** in Phase 1: `popover::FitToContent` measures the content after layout and resizes the popup, which GPUI re-anchors through `xdg_popup.reposition`. The popup keeps an 8 px transparent margin for the drop shadow, outside its window geometry and input region. This took two fork patches: a GPUI positioner fix and `ContextMenu::max_height` (§3.1). Tested by `tests/ui/menu.sh` (a click just below the menu counts as outside).
4. Harmless log noise when a popup closes: `scheduling follow-up frame … window not found`.

Also confirmed: Zed's `[patch.crates-io]` entries for `calloop`, `async-process` and `khronos-egl` are in our dependency tree, so we mirror them (§3.1; `async-task` dropped at v1.33.0-pre).

**Phase 1: Panel (KWin)**
- Per-output top bar: workspace indicator, focused window title, clock, tray, quick settings.
- The tray area is a list of **pluggable items**: built-in applets and third-party SNI icons share one interface (icon, badge, click/scroll handlers, popover). Phase 1 can ship it with few or no items, but not as a hard-coded bar. See `0100-system-tray.md` §4.
- `KwinBackend` for windows and workspaces. Define the `CompositorBackend` trait, including optional capabilities, from what the panel actually needs.
  - **Done (2026-12-15):**
    - `zee_core` holds the model (`Window`, `Workspace`, `Snapshot`) and the `CompositorBackend` trait.
    - Backends report whole objects as upserts and removals, once per dispatch burst, and accept `Request`s (`FocusWindow`, `ActivateWorkspace`).
    - `zee_backend_kwin` uses `org_kde_plasma_window_management` v16–18 and `org_kde_plasma_virtual_desktop_management` on its own connection and thread. Binding them from an ordinary client works (§3.3's open question).
    - The panel shows the workspaces (click to switch) and the focused window's title. `tests/ui/workspaces.sh` covers this, using `zee-dev-window` test windows.
    - Optional capabilities are left until the first one is needed (Night Light).
    - `focused_window` and `workspaces_on(output)` are already shaped for niri's per-output workspaces. Each panel passes its output's connector name (Phase 3).
- `SystemServices` with `zbus` (§3.5), starting with whatever quick settings needs first.
  - zbus 5 (the version GPUI already pulls in), first used for KWin's Night Light (in the KWin backend, since it's compositor-specific). Night Light is a **required** backend feature, with a gamma-ramp implementation for niri; see `0100-system-tray.md`.
- Session integration: start the shell in a Plasma session in place of `plasmashell`. **Done 2026-12-15**: "Plasma (zee)" works on a real login (see "First login" below). Several monitors are still to be checked (`0700`).
  - **Decided: keep Plasma's services, replace only the shell.** Plasma 6 starts each piece as a systemd user unit (`plasma-core.target`, `plasma-workspace.target`), so an opt-in session swaps `plasma-plasmashell.service` for `zee.service` and keeps everything else. The normal "Plasma (Wayland)" login is unchanged.
  - **How** (`plasma/session/`, installed by `script/install-session`; `--uninstall` removes it):
    - The login screen gets "Plasma (zee)" (`/usr/share/wayland-sessions/zee-plasma.desktop`, the one root step; the installer prints it). It runs `zee-session`, which sets `ZEE_SESSION=$XDG_SESSION_ID` and runs `startplasma-wayland` as usual.
    - `zee.service` (enabled into `plasma-core.target`) runs only when `ZEE_SESSION` equals the login's `XDG_SESSION_ID`; a drop-in skips `plasmashell` in exactly that case. `startplasma` exports its whole environment, `XDG_SESSION_ID` included, at every login, so a marker left in the user manager by an earlier zee login never matches a later normal one: every login gets exactly one shell (checked for all four cases of the two variables).
    - Shortcuts: KDE keeps one shortcut configuration for all sessions, so a zee session borrows keys. `zee-session-kwin take` (after zee starts) loads `zee-kwin.js` into KWin at runtime (Meta+Space → `launcher`; KWin's global shortcuts call zee's D-Bus `Run`), saves KWin's "Walk Through Windows" bindings, and moves Alt+Tab / Alt+Shift+Tab to zee's switcher (KWin keeps Meta+Tab). `restore` gives them back exactly as saved, after zee stops, and also before plasmashell starts in a normal login, in case a zee session ended uncleanly.
    - `tests/ui/session.sh` checks that the KWin script loads and reaches zee. The rest needs a real login.
    - **First real login (2026-12-15)** found these bugs, now fixed:
      - SDDM's greeter runs as the `sddm` user. It can't read a private home directory, so `TryExec` names `startplasma-wayland`, not `zee-session`.
      - plasmashell is the one that tells KSplash the "desktop" stage is done. Without it the splash stayed up until its timeout. zee now sends that stage after its first panel is ready (`splash.rs`), with `NoAutoStart` so it never starts a splash itself.
      - KWin's Overview and Window View moved zee's wallpaper around (it's a layer surface, not a Plasma desktop window). `zee-session-kwin` unloads both effects for the running KWin and loads them back on `restore`. zee's own overview is `0800`.
      - After a panel popover closed, KWin focused no window, so the panel showed "Windows" and typing went nowhere. The panel now gives focus back (`compositor.rs` `FocusReturn`), unless something else took it, the workspace changed, or the window is gone. niri already does this itself.
      - A VT switch removes every output. zee closed its last windows, and GPUI's default quit mode then ended the app. zee now uses `QuitMode::Explicit`, and `zee.service` has `Restart=always`.
  - **Plasma pieces, and who provides them in a zee session:**

    | Piece | Unit / where | zee session |
    |---|---|---|
    | KWin, global shortcuts (kglobalaccel is in KWin) | `plasma-kwin_wayland` | Plasma |
    | Session manager, logout dialog (Ctrl+Alt+Del) | `plasma-ksmserver` | Plasma |
    | SNI watcher, other kded modules | `plasma-kded6` | Plasma (zee has no SNI host yet: tray icons don't show; `0100`) |
    | Power management, brightness keys | `plasma-powerdevil` | Plasma (its brightness OSD was drawn by plasmashell: none) |
    | Polkit agent | `plasma-polkit-agent` | Plasma |
    | Portals | `plasma-xdg-desktop-portal-kde` | Plasma |
    | Lock screen | KWin + kscreenlocker | Plasma (themed QML later, `0001`) |
    | KRunner | `plasma-krunner` (D-Bus activated) | Plasma, if bound; zee's launcher on Meta+Space |
    | Panels, desktop, wallpaper | plasmashell | **zee** (panels; the wallpaper is read from Plasma's own setting, `background.rs`) |
    | Notifications server | plasmashell | **zee** (`notifications.rs`; no history or Do Not Disturb yet, `0300`) |
    | Volume keys and OSD (plasma-pa) | plasmashell | **none until `0001`** |
    | Clipboard history (Klipper) | plasmashell | none (so no clash with ours later, `0100`) |
  - **First login (done 2026-12-15, one monitor):** panel, wallpaper, launcher (Meta+Space), app scopes, Alt+Tab, notifications, window list, Night Light and a VT switch all worked, after the fixes listed above. Left over: after a popover closes, zee logs `ERROR gpui::window] scheduling follow-up frame for window …: window not found`, which looks harmless (a frame callback that runs after the popup window is gone). How to install and how to undo it: `script/install-session`, run the printed `sudo` command, log out, pick "Plasma (zee)". Check: zee's panels, Meta+Space, Alt+Tab, Meta+Tab still giving KWin's switcher, `journalctl --user -u zee -b`. Log out, log into normal Plasma and check plasmashell and Alt+Tab are back. If anything goes wrong, from a TTY or the normal session: `~/.local/bin/zee-session-kwin restore` then `script/install-session --uninstall`.

**Order (decided 2026-12-15):** Phase 2, then the niri backend (Phase 3) so niri doesn't fall behind, then Phase 1's session integration, then Phase 4 (`0001`).

**Phase 2: Launcher, window list, Alt-Tab**
- **Entry points (built first, shared):** `zee msg <command>` calls the running zee over D-Bus (`io.github.paradigmpost.Zee`, `Run(command)`; `crates/shell/src/commands.rs`). Features register named commands. Compositor keybindings call these; zee **doesn't grab global keys** (§4).
- **Launcher** in Zed command-palette style: desktop entries, fuzzy match, launch. **Done (2026-12-15)**, `crates/shell/src/launcher/`, tested by `tests/ui/launcher.sh` (niri: open, outside click, toggle, click to launch; KWin also typing, arrows, Enter, Esc, recency):
  - `zee msg launcher` toggles it. An overlay layer surface covering the output the compositor picks (no output requested → the focused one), exclusive keyboard, transparent; the palette sits at 20% of the height, centered, `rems(38)` wide like Zed's. A press outside it, Esc, or losing keyboard focus closes it.
  - Query field: `crates/shell/src/text_input.rs`, adapted from GPUI's `examples/input.rs` (Apache-2.0). It goes through GPUI's platform input handler, so input methods (text-input-v3) work.
  - Desktop entries: own parser (`desktop_entry.rs`); `$XDG_DATA_HOME` then `$XDG_DATA_DIRS`, recursive, `-`-joined IDs, earlier IDs shadow later ones (hidden ones too), `NoDisplay`/`Hidden`/`OnlyShowIn`/`NotShowIn`/`TryExec`, localized `Name`/`GenericName`/`Comment`/`Keywords`. Scanned at startup and again on every open.
  - Ranking (`rank.rs`): `nucleo-matcher` (MPL-2.0) on name, generic name, keywords and program name (name weighs most), plus bonuses when the query starts the field or one of its words; launches (in memory) scale the score up to +30% and order the empty query, most recent first.
  - Launching (`exec.rs`): Exec quoting and field codes per the spec; `Path=`; `Terminal=true` through `xdg-terminal-exec` if installed (else logged, not launched); own process group, null stdio, a thread reaps it. Each app then moves into its own systemd scope, `app-zee-<app id>-<pid>.scope`, through the user manager's `StartTransientUnit` (as GNOME Shell and Plasma do): apps live outside zee's cgroup, so restarting zee's unit doesn't kill them, and resource use is per app. Where there's no systemd on the session bus (nested test sessions) it logs `app scope: … none` and the app runs as a plain child. `cargo test -p zee scope -- --ignored` checks it against the real user manager with a short `sleep`. Not yet: xdg-activation tokens (`0140`).
  - App icons (`app_icons.rs`, `freedesktop-icons` crate): the theme comes from `kdeglobals` `[Icons] Theme`, else `breeze` under KDE, else GTK's setting, else hicolor; then `/usr/share/pixmaps`. `Icon=` may also be an absolute path. Entry icons resolve on the background scan; the window list and Alt-Tab find a window's icon by app id (desktop file ID, `StartupWMClass`, else the app id as an icon name). GPUI draws SVG, gzipped SVGZ and raster images; XPM is skipped.
  - Binding a key (zee grabs none, §4). **niri:** `binds { Mod+Space { spawn "zee" "msg" "launcher"; } }`. **KWin:** System Settings → Keyboard → Shortcuts → Add New → Command or Script, command `zee msg launcher`, then assign e.g. Meta+Space (kglobalaccel stores it in `kglobalshortcutsrc`). The session-integration step should ship this binding instead of asking users to make it.
- **Window list:** a panel dropdown to switch between open windows (most recently focused first; `Snapshot::windows_by_recency`). **Built:** the focused window's title is a button (chevron; "Windows" when nothing is focused) that opens a left-aligned popover (`popover::Anchor` with `Align::Left`) holding a persistent `ui::ContextMenu`, rebuilt live from the compositor snapshot (`crates/shell/src/window_list.rs`). Rows: focused window checked, app id muted, minimized windows dimmed and noted, windows on an inactive workspace noted with its name; `skip_taskbar` windows left out. Choosing sends `FocusWindow`; KWin switches desktop and unminimizes by itself. Tested in `tests/ui/window-list.sh` (KWin only until Phase 3).
- **Alt-Tab:** a GPUI switcher overlay on both compositors, in most-recently-used order, without thumbnails. The compositor binds Alt+Tab to a zee command; the overlay takes the keyboard and commits on Alt release. A themed QML layout for KWin's own switcher is an unaccepted alternative: `0400-kwin-qml-alt-tab.md`.
  - **Built** (`crates/shell/src/switcher.rs`, test `tests/ui/alt-tab.sh`, KWin only until Phase 3). Commands `switcher-next` / `switcher-previous`: when closed, open selecting the previous window (or the last, going backwards); when open, move the selection. The overlay is a layer surface (Overlay layer, exclusive keyboard, no anchors) with no output given, so the compositor centers it on the focused output. Tab / Shift+Tab / arrows move, Enter or a click commits, Esc cancels, and releasing every modifier except Shift (Alt, or Super / Ctrl if bound that way) commits; a quick tap commits at once, because the compositor's first modifier report already shows Alt up. Commit is `Request::FocusWindow`. KWin deactivates the active window while the overlay has the keyboard (the panel's title blanks) and reactivates it on cancel.
  - **Which windows:** all workspaces, minimized ones included (muted, tagged "minimized"; KWin restores a minimized window when it's activated), `skip_taskbar` ones left out. Rows show title and app id.
  - **Binding it** (part of session integration; nothing is registered in a user's real config, and `script/nested` starts KWin with `--no-global-shortcuts`). While the overlay is open, a repeated Alt+Tab reaches either the overlay (as Tab) or the compositor (another `switcher-next`): both advance.
    - KWin: free Alt+Tab and Alt+Shift+Tab from TabBox in the zee session's `kglobalshortcutsrc` (`[kwin]` `Walk Through Windows` and `Walk Through Windows (Reverse)` set to `none`), then bind them to zee. Either a KWin script (`registerShortcut("zee: Switch Windows", "…", "Alt+Tab", () => callDBus("io.github.paradigmpost.Zee", "/io/github/paradigmpost/Zee", "io.github.paradigmpost.Zee1", "Run", "switcher-next"))`, no process per press), or a command shortcut (System Settings → Shortcuts → Add Command: `zee msg switcher-next`).
    - niri: `binds { Alt+Tab { spawn "zee" "msg" "switcher-next"; } Alt+Shift+Tab { spawn "zee" "msg" "switcher-previous"; } }` (replacing any `Alt+Tab` bind niri's own config has).

**Phase 3: niri backend** (done 2026-12-15, except checks on a real niri)
- `crates/backend-niri/src/ipc.rs`: windows and workspaces from niri's IPC (`niri-ipc` 26.4, matching niri 26.04; unknown events are skipped). The event stream feeds `niri_ipc::state::EventStreamState`; after each event the backend reports what changed in zee's model. New windows arrive ordered by niri's focus timestamps, so zee's focus history starts out right. Actions (`FocusWindow`, `FocusWorkspace` by id) go over a short connection each, off the UI thread. If the IPC is missing, Night Light still works.
- Per-output workspaces: each panel knows its output's connector name (GPUI fork: `PlatformDisplay::name`) and shows that output's workspaces.
- Portability leaks found and fixed: popover keyboard focus (the panel asks for focus while a popover is open), popover sizing on niri (GPUI fork), and the window-list button showing "Windows" while niri reports no focused window during a popover.
- Every UI scenario runs on niri. KWin-only steps: minimizing, virtual desktops via D-Bus, held-Alt switcher steps and popup keyboard steps (virtual-keyboard limits, §3.7).
- **To check on a real niri (TTY):** gamma Night Light; keyboard navigation in panel popovers; holding Alt in the switcher. Tracked in `0001` §6.
- Popover width: a popover grows only to its content's minimum width (the window list sets one). Not a blocker; its own plan: `0600-popover-sizing.md`.

**Phase 4: Lock screen, OSDs, notifications, polish** — moved to [`0001-lock-osd-polish.md`](0001-lock-osd-polish.md) (notifications: [`0300-notifications.md`](0300-notifications.md)).

**Later:** system tray & quick-settings applets (`0100-system-tray.md`), then network/Bluetooth/battery/media (`0200-extra-tray-applets.md`); overview / Exposé, window animations, thumbnails (`0800`); upstreaming our fork patches (`0110`).

## 6. Deferred: overview, Exposé, window animations

Moved to [`0800-overview-animations.md`](0800-overview-animations.md).

## 7. Open questions

- Contribute fixes and session-lock (needed for niri only) to upstream GPUI vs. carry patches: see `0110`.
- Accessibility: GPUI's AccessKit status on Linux, and whether niri's and KWin's screen-reader support covers layer-shell surfaces. Moved to `0140`.

Resolved:
- How much of Plasma to keep: all of it except plasmashell (2026-12-15, Phase 1 session integration). **Reopened** the same day by `0005`: logins without Plasma, "Zee (niri)" then "Zee (KWin)"; "Plasma (zee)" stays meanwhile.
- Name: **`zee`**. Layout: Cargo workspace (§3).
- Pinning: superseded 2026-12-15 by thin forks tracking Zed pre-releases (§3.1).
- License: GPL-3.0-or-later, following Zed's layout (§3.4).

## 8. References

- GPUI: https://github.com/zed-industries/gpui (Apache-2.0); in-tree in Zed up to v1.32.x, split out by zed-industries/zed #68052
- Zed licensing model (README "Licensing", `LICENSE-GPL`, `script/licenses/`): https://github.com/zed-industries/zed/tree/v1.32.0
- cargo-about: https://github.com/EmbarkStudios/cargo-about
- Zed `ui` / `theme`: https://github.com/zed-industries/zed/tree/main/crates (GPL-3.0-or-later)
- GPUI layer-shell PR: zed-industries/zed #35610
- Prior art: gpui-shell (GPUI bar for Hyprland/niri) — https://andre-brandao.github.io/gpui-shell ; Quickshell (Qt/QML shell toolkit) and shells built on it (DankMaterialShell, Noctalia)
- GPUI Kit (Longbridge): https://gpui-kit.com — `gpui-base` is a possible unstyled-behavior fallback
- KWin QML effects: https://develop.kde.org/docs/plasma/kwineffect
- niri animations / custom shaders: https://niri-wm.github.io/niri/Configuration:-Animations
- Protocols: wlr-layer-shell-unstable-v1, ext-session-lock-v1, ext-foreign-toplevel-list-v1, ext-workspace-v1, ext-image-copy-capture-v1 (https://wayland.app/protocols)
