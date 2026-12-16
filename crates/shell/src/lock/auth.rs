//! Authentication for the lock screen: PAM, service `zee-lock`
//! (`/etc/pam.d/zee-lock`, installed by `script/install-niri-session`).
//!
//! Like kscreenlocker's, the conversation starts before anyone types and runs
//! on its own thread: when PAM prompts, the UI asks and the thread waits for
//! the answer. So PAM's own prompts and messages show (faillock's "account
//! locked", a fingerprint reader's "place your finger"), and an account with
//! no password unlocks without one. After a failure a new conversation starts.
//!
//! Stand-ins, which never touch the real account (a wrong password would
//! count against it in `pam_faillock`):
//! - debug builds: `ZEE_LOCK_TEST_PASSWORD` replaces PAM with a check against
//!   that password;
//! - the preview (`zee lock-screen --preview`) and nested sessions
//!   (`ZEE_LOCK_NO_PAM`, set by `script/nested`) never use PAM: they take the
//!   test password if there is one, and otherwise nothing unlocks.

use std::ffi::{CStr, CString};

use async_channel::{Receiver, Sender};
use pam_client::{ConversationHandler, ErrorCode, Flag};

const PAM_SERVICE: &str = "zee-lock";

/// `zee-lock`, or `login`'s rules if its file isn't installed yet: without it
/// PAM would use `other`, which denies everyone, and nobody could unlock.
fn pam_service() -> &'static str {
    let installed = ["/etc/pam.d", "/usr/lib/pam.d"]
        .iter()
        .any(|dir| std::path::Path::new(dir).join(PAM_SERVICE).exists());
    if installed {
        PAM_SERVICE
    } else {
        log::warn!(
            "lock: /etc/pam.d/{PAM_SERVICE} isn't installed (script/install-niri-session); using login's"
        );
        "login"
    }
}

/// From the conversation to the UI.
#[derive(Debug)]
pub enum Event {
    /// PAM asks something; answer with [`Auth::answer`].
    Prompt {
        text: String,
        secret: bool,
    },
    Info(String),
    Error(String),
    /// The conversation ended. `prompted`: whether it asked anything, so an
    /// account without a password still needs a deliberate "Unlock".
    Done {
        result: Result<(), String>,
        prompted: bool,
    },
}

/// The UI's end of the conversation thread.
pub struct Auth {
    pub events: Receiver<Event>,
    answers: Sender<String>,
}

impl Auth {
    /// Starts conversing for `user`. Runs until a conversation succeeds.
    pub fn start(user: String, preview: bool) -> Self {
        let (events_tx, events) = async_channel::unbounded();
        let (answers, answers_rx) = async_channel::unbounded();
        std::thread::Builder::new()
            .name("zee-lock-auth".into())
            .spawn(move || {
                loop {
                    let mut prompted = false;
                    let result = converse(&user, preview, &events_tx, &answers_rx, &mut prompted);
                    let ok = result.is_ok();
                    if events_tx
                        .send_blocking(Event::Done { result, prompted })
                        .is_err()
                        || ok
                    {
                        break;
                    }
                }
            })
            .expect("spawning the authentication thread");
        Self { events, answers }
    }

    pub fn answer(&self, text: String) {
        self.answers.send_blocking(text).ok();
    }
}

/// The password tests stand in for the real one: debug builds only.
fn test_password() -> Option<std::ffi::OsString> {
    #[cfg(debug_assertions)]
    return std::env::var_os("ZEE_LOCK_TEST_PASSWORD");
    #[cfg(not(debug_assertions))]
    None
}

fn converse(
    user: &str,
    preview: bool,
    events: &Sender<Event>,
    answers: &Receiver<String>,
    prompted: &mut bool,
) -> Result<(), String> {
    let no_pam = std::env::var_os("ZEE_LOCK_NO_PAM").is_some();
    if preview || no_pam || test_password().is_some() {
        // Without a test password, nothing unlocks it.
        let expected = test_password();
        // tests/ui/lock.sh types only after seeing this.
        log::info!("lock: stand-in authenticator");
        *prompted = true;
        events
            .send_blocking(Event::Prompt {
                text: "Password: ".into(),
                secret: true,
            })
            .ok();
        let answer = answers
            .recv_blocking()
            .map_err(|_| "cancelled".to_string())?;
        return if expected.as_deref().and_then(|e| e.to_str()) == Some(answer.as_str()) {
            Ok(())
        } else {
            Err("Wrong password".into())
        };
    }

    // PAM starts only once there's an answer. A conversation cut short (the
    // locker quitting or crashing while PAM waits) counts as a failure in
    // pam_faillock: three crashes once locked the account (2026-12-16).
    events
        .send_blocking(Event::Prompt {
            text: "Password: ".into(),
            secret: true,
        })
        .map_err(|_| "cancelled".to_string())?;
    let first = answers
        .recv_blocking()
        .map_err(|_| "cancelled".to_string())?;
    // Pressing Enter was the deliberate act, even if PAM asks nothing.
    *prompted = true;
    let conversation = Conversation {
        events: events.clone(),
        answers: answers.clone(),
        pending: Some(first),
        prompted: true,
        last_error: None,
    };
    let service = pam_service();
    // tests/ui/lock.sh won't type after this.
    log::info!("lock: PAM service {service}");
    let mut context = pam_client::Context::new(service, Some(user), conversation)
        .map_err(|err| format!("PAM: {err}"))?;
    let result = context.authenticate(Flag::empty());
    *prompted = *prompted || context.conversation().prompted;
    if let Err(err) = result {
        // PAM's own explanation (e.g. faillock's) beats a generic one.
        return Err(context
            .conversation_mut()
            .last_error
            .take()
            .unwrap_or_else(|| match err.code() {
                ErrorCode::AUTH_ERR => "Wrong password".to_string(),
                ErrorCode::MAXTRIES => "Too many attempts".to_string(),
                _ => err.to_string(),
            }));
    }
    match context.acct_mgmt(Flag::empty()) {
        // An expired password still proves who's there; changing it is for a
        // login, not the lock screen.
        Ok(()) => {}
        Err(err) if err.code() == ErrorCode::NEW_AUTHTOK_REQD => {}
        Err(err) => return Err(format!("Account: {err}")),
    }
    // Kerberos tickets and the like; not everyone has any.
    context
        .reinitialize_credentials(Flag::REFRESH_CRED)
        .map_err(|err| log::debug!("lock: refreshing credentials: {err}"))
        .ok();
    Ok(())
}

struct Conversation {
    events: Sender<Event>,
    answers: Receiver<String>,
    /// The answer typed before PAM started.
    pending: Option<String>,
    prompted: bool,
    last_error: Option<String>,
}

impl Conversation {
    fn ask(&mut self, prompt: &CStr, secret: bool) -> Result<CString, ErrorCode> {
        self.prompted = true;
        // PAM's first password prompt takes what was already typed.
        if secret && let Some(answer) = self.pending.take() {
            return CString::new(answer).map_err(|_| ErrorCode::CONV_ERR);
        }
        self.events
            .send_blocking(Event::Prompt {
                text: prompt.to_string_lossy().into_owned(),
                secret,
            })
            .map_err(|_| ErrorCode::CONV_ERR)?;
        let answer = self
            .answers
            .recv_blocking()
            .map_err(|_| ErrorCode::CONV_ERR)?;
        CString::new(answer).map_err(|_| ErrorCode::CONV_ERR)
    }
}

impl ConversationHandler for Conversation {
    fn prompt_echo_on(&mut self, prompt: &CStr) -> Result<CString, ErrorCode> {
        self.ask(prompt, false)
    }

    fn prompt_echo_off(&mut self, prompt: &CStr) -> Result<CString, ErrorCode> {
        self.ask(prompt, true)
    }

    fn text_info(&mut self, msg: &CStr) {
        self.events
            .send_blocking(Event::Info(msg.to_string_lossy().into_owned()))
            .ok();
    }

    fn error_msg(&mut self, msg: &CStr) {
        let msg = msg.to_string_lossy().into_owned();
        self.last_error = Some(msg.clone());
        self.events.send_blocking(Event::Error(msg)).ok();
    }
}
