//! zee's lock screen for niri (plans/0005 "Decided", 1.2): `zee lock-screen`,
//! its own process, so a crash in the shell can't strand a locked screen.
//!
//! It locks the session with `ext-session-lock-v1` (GPUI's
//! `WindowKind::SessionLock`), one lock window per display, and looks like the
//! KWin one (`plasma/session/shell/contents/lockscreen/`, plans/0001 §2): the
//! wallpaper dimmed (GPUI has no blur), a large clock and the date, and a card
//! with the user's name, a password field and a line for PAM's messages.
//!
//! The shell starts it (`screensaver.rs`) and reads its stdout: a `locked`
//! line once the compositor has locked. An `unlock` line on its stdin unlocks
//! without a password: the shell sends one for logind's `Unlock`
//! (`loginctl unlock-session`, which takes an admin), as kscreenlocker does. Exit status: 0 unlocked; 2 the
//! compositor refused the lock (another locker holds it); 1 anything else.
//! If this process dies while locked, the compositor keeps the session locked
//! and the shell starts a new one.
//!
//! `zee lock-screen --preview` shows the same screen in an ordinary window,
//! without locking: niri doesn't capture a locked screen, so this is what
//! tests screenshot.
//!
//! Log lines for tests: `lock: locked`, `lock: prompt`, `lock: failed: …`,
//! `lock: unlocked`.

mod auth;

use std::{
    io::Write as _,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicI32, Ordering},
    time::Duration,
};

use gpui::{
    Animation, AnimationExt as _, App, Context, DisplayEvent, DisplayId, Entity, FocusHandle,
    Focusable, FontWeight, KeyBinding, ObjectFit, QuitMode, Render, SharedString, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, actions,
    img, session_lock::SessionLockState,
};
use gpui_platform::application;
use ui::prelude::*;

use crate::{
    icons::Icons,
    text_input::{self, TextInput},
    theme_settings::ShellThemeSettings,
};

actions!(lock_screen, [Submit, Clear]);

const KEY_CONTEXT: &str = "LockScreen";

static EXIT_CODE: AtomicI32 = AtomicI32::new(1);
static PREVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Runs the lock screen until it unlocks. Returns the exit status.
pub fn run(preview: bool) -> i32 {
    PREVIEW.store(preview, Ordering::SeqCst);
    let Some(user) = std::env::var("USER").ok().filter(|user| !user.is_empty()) else {
        log::error!("lock: $USER isn't set");
        return 1;
    };

    let app = application().with_assets(Icons::default());
    // A locker must outlive its windows: when every display disconnects
    // (monitor sleep/DPMS, VT switch), its lock surfaces close while the
    // compositor keeps the session locked; new ones open when a display returns.
    let app = if preview {
        app
    } else {
        app.with_quit_mode(QuitMode::Explicit)
    };
    app.run(move |cx: &mut App| {
        theme::init(theme::LoadThemes::JustBase, cx);
        theme::set_theme_settings_provider(Box::new(ShellThemeSettings::new()), cx);
        text_input::init(cx);
        cx.bind_keys([
            KeyBinding::new("enter", Submit, Some(KEY_CONTEXT)),
            KeyBinding::new("escape", Clear, Some(KEY_CONTEXT)),
        ]);

        let state = cx.new(|cx| LockState::new(user, cx));
        for display in cx.displays() {
            LockState::open(&state, display.id(), cx);
        }
        cx.observe_displays({
            let state = state.clone();
            move |event, cx| match event {
                DisplayEvent::Added(id) => {
                    log::info!("lock: display {id:?} added");
                    LockState::open(&state, id, cx);
                }
                DisplayEvent::Removed(id) => {
                    log::info!("lock: display {id:?} removed");
                    LockState::close(&state, id, cx);
                }
                _ => {}
            }
        })
        .detach();
    });
    EXIT_CODE.load(Ordering::SeqCst)
}

/// Where the conversation with PAM is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Before PAM's first prompt, and between attempts.
    Waiting,
    /// PAM asked; the field takes the answer.
    Prompt,
    /// Answered; PAM is checking.
    Busy,
    /// PAM succeeded without asking (no password set, a fingerprint): unlock
    /// on Enter or click rather than at once, so locking still means something.
    UnlockWithoutPassword,
    Unlocked,
}

/// Shared by every display's lock window.
struct LockState {
    display_name: SharedString,
    wallpaper: Option<PathBuf>,
    auth: Rc<auth::Auth>,
    phase: Phase,
    /// The line under the field: PAM's message or an error.
    message: Option<(SharedString, bool)>,
    /// Bumped on each failure: restarts the card's shake.
    failures: usize,
    /// Whether the current PAM prompt hides input (passwords yes, OTPs no).
    masked: bool,
    lock: SessionLockState,
    windows: Vec<(DisplayId, WindowHandle<LockView>)>,
}

impl LockState {
    fn new(user: String, cx: &mut Context<Self>) -> Self {
        let display_name = real_name(&user).unwrap_or_else(|| user.clone()).into();
        let wallpaper = cx.displays().first().and_then(|display| {
            let size = display.bounds().size;
            crate::background::wallpaper_for((f32::from(size.width), f32::from(size.height)))
        });
        let auth = Rc::new(auth::Auth::start(user, PREVIEW.load(Ordering::SeqCst)));

        // PAM's side of the conversation.
        let events = auth.events.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |this, cx| this.handle_auth(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        // The shell's `unlock` (logind's Unlock). End of input is no
        // reason to unlock: the shell may just have died.
        let (unlocks_tx, unlocks) = async_channel::bounded(1);
        std::thread::Builder::new()
            .name("zee-lock-stdin".into())
            .spawn(move || {
                use std::io::BufRead as _;
                for line in std::io::stdin().lock().lines() {
                    match line {
                        Ok(line) if line.trim() == "unlock" => {
                            unlocks_tx.send_blocking(()).ok();
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
            })
            .ok();
        cx.spawn(async move |this, cx| {
            while unlocks.recv().await.is_ok() {
                if this
                    .update(cx, |this, cx| {
                        log::info!("lock: unlock requested by the shell (logind)");
                        this.unlock(cx)
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        // The lock's state, and the clock.
        cx.spawn(async move |this, cx| {
            loop {
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
            }
        })
        .detach();

        Self {
            display_name,
            wallpaper,
            auth,
            phase: Phase::Waiting,
            message: None,
            failures: 0,
            masked: true,
            lock: SessionLockState::Pending,
            windows: Vec::new(),
        }
    }

    fn open(state: &Entity<Self>, id: DisplayId, cx: &mut App) {
        let Some(display) = cx.displays().into_iter().find(|d| d.id() == id) else {
            return;
        };
        let preview = PREVIEW.load(Ordering::SeqCst);
        {
            let current = state.read(cx);
            if preview && !current.windows.is_empty() {
                return;
            }
            if current.windows.iter().any(|(d, _)| *d == id) {
                return;
            }
            if current.phase == Phase::Unlocked && current.lock != SessionLockState::Locked {
                return;
            }
        }
        if state.read(cx).wallpaper.is_none() {
            let size = display.bounds().size;
            let wallpaper =
                crate::background::wallpaper_for((f32::from(size.width), f32::from(size.height)));
            state.update(cx, |state, _| state.wallpaper = wallpaper);
        }
        let options = WindowOptions {
            titlebar: None,
            display_id: Some(id),
            // The compositor sizes a lock surface to the output.
            window_bounds: Some(WindowBounds::Windowed(display.bounds())),
            app_id: Some(
                if preview {
                    "zee-lock-preview"
                } else {
                    "zee-lock"
                }
                .to_string(),
            ),
            window_background: WindowBackgroundAppearance::Opaque,
            kind: if preview {
                WindowKind::Normal
            } else {
                WindowKind::SessionLock
            },
            ..Default::default()
        };
        let view_state = state.clone();
        let open = cx.open_window(options, |window, cx| {
            cx.new(|cx| LockView::new(view_state, window, cx))
        });
        let state = state.clone();
        cx.spawn(async move |cx| {
            let opened = open.await;
            cx.update(|cx| match opened {
                Ok(handle) => state.update(cx, |state, cx| {
                    state.windows.push((id, handle));
                    // Unlocked (e.g. via logind) while no display was attached:
                    // release the session lock now that we have a window handle.
                    if state.phase == Phase::Unlocked {
                        state.finish_unlock(cx);
                    }
                }),
                Err(err) => {
                    log::error!("lock: can't lock display {id:?}: {err:#}");
                    // Without a lock window or an active lock there's nothing
                    // holding the session; if already locked, stay alive for
                    // the next display.
                    let current = state.read(cx);
                    if current.windows.is_empty() && current.lock != SessionLockState::Locked {
                        cx.quit();
                    }
                }
            })
        })
        .detach();
    }

    fn close(state: &Entity<Self>, id: DisplayId, cx: &mut App) {
        let handles: Vec<_> = state.update(cx, |state, _| {
            let (gone, kept) = state.windows.drain(..).partition(|(d, _)| *d == id);
            state.windows = kept;
            gone
        });
        for (_, handle) in handles {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    }

    /// Follows the lock's state, and redraws the clock.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let state = self.windows.first().and_then(|(_, handle)| {
            handle
                .update(cx, |_, window, _| window.session_lock_state())
                .ok()
                .flatten()
        });
        if let Some(state) = state
            && state != self.lock
        {
            self.lock = state;
            match state {
                SessionLockState::Locked => {
                    log::info!("lock: locked");
                    // For the shell (screensaver.rs).
                    let mut stdout = std::io::stdout();
                    writeln!(stdout, "locked")
                        .and_then(|()| stdout.flush())
                        .ok();
                }
                SessionLockState::Finished => {
                    log::error!("lock: the compositor refused or ended the lock");
                    EXIT_CODE.store(2, Ordering::SeqCst);
                    cx.quit();
                }
                SessionLockState::Pending | SessionLockState::Unlocked => {}
            }
        }
        cx.notify();
    }

    fn handle_auth(&mut self, event: auth::Event, cx: &mut Context<Self>) {
        match event {
            auth::Event::Prompt { text, secret } => {
                log::info!("lock: prompt");
                self.phase = Phase::Prompt;
                self.masked = secret;
                // A one-time code shows as typed; a password doesn't.
                for (_, handle) in &self.windows {
                    handle
                        .update(cx, |view, _, cx| {
                            view.input
                                .update(cx, |input, cx| input.set_masked(secret, cx))
                        })
                        .ok();
                }
                // The usual password prompt goes without saying; others
                // (a one-time code, "Retype…") are shown.
                let text = text.trim().trim_end_matches(':').trim();
                if !text.is_empty() && !text.eq_ignore_ascii_case("password") {
                    self.message = Some((text.to_string().into(), false));
                }
            }
            auth::Event::Info(text) => self.message = Some((text.into(), false)),
            auth::Event::Error(text) => self.message = Some((text.into(), true)),
            auth::Event::Done {
                result: Ok(()),
                prompted,
            } => {
                if prompted {
                    self.unlock(cx);
                } else {
                    self.phase = Phase::UnlockWithoutPassword;
                    self.message = None;
                }
            }
            auth::Event::Done {
                result: Err(err), ..
            } => {
                log::info!("lock: failed: {err}");
                self.phase = Phase::Waiting;
                self.message = Some((err.into(), true));
                self.failures += 1;
                for (_, handle) in &self.windows {
                    handle
                        .update(cx, |view, _, cx| {
                            view.input.update(cx, |input, cx| input.clear(cx))
                        })
                        .ok();
                }
            }
        }
        cx.notify();
    }

    fn submit(&mut self, password: String, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Prompt => {
                self.phase = Phase::Busy;
                self.message = None;
                self.auth.answer(password);
                cx.notify();
            }
            Phase::UnlockWithoutPassword => self.unlock(cx),
            Phase::Waiting | Phase::Busy | Phase::Unlocked => {}
        }
    }

    fn unlock(&mut self, cx: &mut Context<Self>) {
        if self.phase == Phase::Unlocked {
            return;
        }
        self.phase = Phase::Unlocked;
        log::info!("lock: unlocked");
        if self.windows.is_empty() && self.lock == SessionLockState::Locked {
            // Stay alive until a display returns so we can call unlock_session()
            // instead of exiting while the compositor still holds the lock.
            log::info!("lock: no displays attached; will unlock when one connects");
            return;
        }
        self.finish_unlock(cx);
    }

    fn finish_unlock(&mut self, cx: &mut Context<Self>) {
        if let Some((_, handle)) = self.windows.first() {
            handle
                .update(cx, |_, window, _| window.unlock_session())
                .ok();
        }
        for (_, handle) in self.windows.drain(..) {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
        EXIT_CODE.store(0, Ordering::SeqCst);
        cx.quit();
    }
}

/// One display's lock window.
struct LockView {
    state: Entity<LockState>,
    input: Entity<TextInput>,
    focus: FocusHandle,
}

impl LockView {
    fn new(state: Entity<LockState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let masked = state.read(cx).masked;
        let input = cx.new(|cx| {
            let input = TextInput::new("Password", cx);
            if masked { input.masked() } else { input }
        });
        // Typing clears a shown error.
        cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
            // Not the field being emptied after a failure.
            if input.read(cx).text().is_empty() {
                return;
            }
            this.state.update(cx, |state, cx| {
                if state.message.as_ref().is_some_and(|(_, error)| *error) {
                    state.message = None;
                    cx.notify();
                }
            })
        })
        .detach();
        input.focus_handle(cx).focus(window, cx);
        Self {
            state,
            input,
            focus: cx.focus_handle(),
        }
    }

    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        let password = self.input.read(cx).text().to_string();
        self.state
            .update(cx, |state, cx| state.submit(password, cx));
    }

    fn clear(&mut self, _: &Clear, _: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.clear(cx));
    }
}

impl Focusable for LockView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for LockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();
        let state = self.state.read(cx);
        let now = chrono::Local::now();
        let phase = state.phase;

        let clock = v_flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    // Zed's mono face: a clock suits it (plans/0001 §6).
                    .font_family(crate::theme_settings::MONO_FONT_FAMILY)
                    .font_weight(FontWeight::LIGHT)
                    .text_size(px(88.))
                    .line_height(px(100.))
                    .text_color(colors.text)
                    .child(now.format("%H:%M").to_string()),
            )
            .child(
                div()
                    .text_size(px(18.))
                    .text_color(colors.text_muted)
                    .child(now.format("%A, %B %-d").to_string()),
            );

        let input_focused = self.input.focus_handle(cx).is_focused(window);
        let field = div()
            .w_full()
            .h(px(32.))
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .bg(colors.editor_background)
            .border_1()
            .border_color(if input_focused {
                colors.border_focused
            } else {
                colors.border_variant
            })
            .child(div().w_full().child(self.input.clone()));

        let unlock_button = Button::new("unlock", "Unlock")
            .full_width()
            .style(ButtonStyle::Filled)
            .on_click(cx.listener(|this, _, _, cx| {
                this.state
                    .update(cx, |state, cx| state.submit(String::new(), cx))
            }));

        let (line, is_error): (SharedString, bool) = match (&state.message, phase) {
            (_, Phase::Busy) => ("Unlocking…".into(), false),
            (Some((text, error)), _) => (text.clone(), *error),
            (None, Phase::UnlockWithoutPassword) => ("Press Enter to unlock".into(), false),
            (None, _) => ("Enter your password to unlock".into(), false),
        };

        let card = v_flex()
            .w(px(340.))
            .p_4()
            .gap_2()
            .rounded_lg()
            .bg(colors.elevated_surface_background)
            .border_1()
            .border_color(colors.border_variant)
            .child(
                Label::new(state.display_name.clone())
                    .weight(FontWeight::MEDIUM)
                    .truncate(),
            )
            .map(|card| {
                if phase == Phase::UnlockWithoutPassword {
                    card.child(unlock_button)
                } else {
                    card.child(field)
                }
            })
            .child(Label::new(line).size(LabelSize::Small).color(if is_error {
                Color::Error
            } else {
                Color::Muted
            }));
        let card = if state.failures > 0 {
            card.with_animation(
                ("shake", state.failures),
                Animation::new(Duration::from_millis(300)),
                |card, t| {
                    let offset = (t * std::f32::consts::PI * 4.).sin() * 8. * (1. - t);
                    card.ml(px(offset * 2.))
                },
            )
            .into_any_element()
        } else {
            card.into_any_element()
        };

        div()
            .id("lock-screen")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::clear))
            .size_full()
            .relative()
            .bg(colors.background)
            .text_color(colors.text)
            // A click anywhere puts the keyboard back in the field.
            .on_click(cx.listener(|this, _, window, cx| {
                this.input.focus_handle(cx).focus(window, cx);
            }))
            .when_some(state.wallpaper.clone(), |this, path| {
                this.child(
                    img(path)
                        .absolute()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
            .when(state.wallpaper.is_some(), |this| {
                this.child(
                    div()
                        .absolute()
                        .size_full()
                        .bg(colors.background.opacity(0.85)),
                )
            })
            .child(
                v_flex()
                    .absolute()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap(px(48.))
                    .child(clock)
                    .child(card),
            )
    }
}

/// The full name from the passwd entry (`GECOS`, up to the first comma).
fn real_name(user: &str) -> Option<String> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        (fields.next()? == user).then_some(())?;
        let gecos = fields.nth(3)?;
        let name = gecos.split(',').next()?.trim();
        (!name.is_empty()).then(|| name.to_string())
    })
}
