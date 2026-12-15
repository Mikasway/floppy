//! Signing in to RetroAchievements on the console: the username and the password come from the
//! on-screen keyboard, the login runs on its own thread so the menus keep moving, and only the
//! token the server hands back is written, in `Config/retroachievements.toml`. The copies of
//! the password Floppy holds are overwritten once the request is answered: best effort, as the
//! HTTP stack's own buffers are out of reach.

use std::path::Path;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use slot_achievements::LoginError;

/// The longest username RetroAchievements takes; the password is capped too, as a bound.
pub const MAX_USERNAME: usize = 64;
pub const MAX_PASSWORD: usize = 256;

pub const USERNAME_TITLE: &str = "RetroAchievements Username";
pub const PASSWORD_TITLE: &str = "RetroAchievements Password";

/// How a login is made: `slot_achievements::login` on the console, a stand-in in tests.
pub type Login = fn(&Path, &str, &str) -> Result<(), LoginError>;

fn real_login(root: &Path, username: &str, password: &str) -> Result<(), LoginError> {
    let version = crate::build_info::Build::current().version;
    slot_achievements::login(root, version, username, password)
}

/// What a finished login says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    SignedIn,
    /// RetroAchievements refused this username and password.
    Refused,
    /// RetroAchievements could not be reached.
    Offline,
    /// Anything else: the answer, the card or the thread.
    Failed,
}

/// Why a username or a password is sent back to the keyboard.
pub fn refusal(text: &str, max: usize) -> Option<&'static str> {
    if text.trim().is_empty() {
        Some("Type something first")
    } else if text.chars().count() > max {
        Some("Too long")
    } else {
        None
    }
}

pub struct RaSignIn {
    login: Login,
    account: Option<String>,
    pending: Option<(String, Receiver<Result<(), LoginError>>)>,
    /// A sign-out waiting for the achievements service to stop its workers.
    signing_out: bool,
}

impl Default for RaSignIn {
    fn default() -> Self {
        Self::with_login(real_login)
    }
}

impl RaSignIn {
    pub fn with_login(login: Login) -> Self {
        Self {
            login,
            account: None,
            pending: None,
            signing_out: false,
        }
    }

    /// Reads the account in use from the card.
    pub fn load(&mut self, root: &Path) {
        self.account = slot_achievements::account(root);
    }

    pub fn account(&self) -> Option<&str> {
        self.account.as_deref()
    }

    /// A login or a sign-out is still out: no other starts.
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.signing_out
    }

    pub fn signing_out(&self) -> bool {
        self.signing_out
    }

    /// Starts logging in, on a thread of its own. One login at a time: `false` while another
    /// is still out, or when the thread cannot start (the password is wiped either way).
    pub fn submit(&mut self, root: &Path, username: &str, password: String) -> bool {
        if self.busy() {
            wipe(password);
            return false;
        }
        let (tx, rx) = channel();
        let (root, name, login) = (root.to_path_buf(), username.trim().to_string(), self.login);
        let worker = name.clone();
        let spawned = std::thread::Builder::new()
            .name("slot-ra-login".into())
            .spawn(move || {
                let said = run(login, &root, &worker, password);
                let _ = tx.send(said);
            });
        if spawned.is_err() {
            eprintln!("slot: achievements: the sign-in could not start");
            return false;
        }
        self.pending = Some((name, rx));
        true
    }

    /// The login's answer, once it has one. A signed-in account restarts the service.
    pub fn poll(&mut self) -> Option<Outcome> {
        let (name, rx) = self.pending.as_ref()?;
        let said = match rx.try_recv() {
            Ok(said) => said,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(LoginError::Failed),
        };
        let name = name.clone();
        self.pending = None;
        Some(match said {
            Ok(()) => {
                eprintln!("slot: achievements: signed in on the console");
                self.account = Some(name);
                crate::achievements::account_changed();
                Outcome::SignedIn
            }
            Err(LoginError::Refused) => Outcome::Refused,
            Err(LoginError::Offline) => Outcome::Offline,
            Err(LoginError::Failed) => Outcome::Failed,
        })
    }

    /// Starts signing out: the account leaves the menu at once. The token's files go once the
    /// achievements service has stopped its workers (`Achievements::sign_out`), and
    /// [`Self::signed_out`] says how that went.
    pub fn sign_out(&mut self) {
        self.account = None;
        self.signing_out = true;
    }

    /// The sign-out's end. A file that stayed leaves the account as the card still has it.
    pub fn signed_out(&mut self, root: &Path, gone: bool) {
        self.signing_out = false;
        if !gone {
            self.load(root);
        }
    }
}

fn run(login: Login, root: &Path, username: &str, password: String) -> Result<(), LoginError> {
    let said = login(root, username, &password);
    wipe(password);
    said
}

/// Overwrites a password before its memory is given back.
pub fn wipe(password: String) {
    let mut bytes = password.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}
