//! The Musicat account signed in through the system browser. It stands apart from the provider
//! session: the library still opens through the Musicat provider, and this only proves who the
//! person is to the Musicat API. Nothing is kept past the run yet.

use gpui::{Context, Task};
use i18n::t;
use identity::{Attempt, Config, Pages, Problem};
use tokio::sync::oneshot;

use crate::{Io, join};

/// Where a browser sign-in stands.
#[derive(Clone, Debug, Default)]
pub enum AccountState {
    /// Nothing is signed in through the browser and no attempt is under way.
    #[default]
    Idle,
    /// The browser is open, or about to be, and the app waits for it to come back.
    Waiting,
    /// The Musicat API knows the account.
    SignedIn(identity::Account),
    /// The last attempt ended without an account, for the reason it names when it has one.
    Failed(Option<Problem>),
}

pub struct Account {
    /// Where the sign-in goes. `None` when no client id is configured, which leaves it off.
    config: Option<Config>,
    state: AccountState,
    /// Dropping it ends the wait for the browser and closes the listener.
    cancel: Option<oneshot::Sender<()>>,
    task: Option<Task<()>>,
}

impl Default for Account {
    /// Reads the configuration once: a run without a client id never offers browser sign-in.
    fn default() -> Self {
        let config = match Config::configured() {
            Ok(Some(config)) => {
                log::info!(
                    "account: browser sign-in goes to {} and asks {}",
                    config.issuer,
                    config.api
                );
                Some(config)
            }
            Ok(None) => {
                log::info!("account: MUSICAT_CLIENT_ID is not set, so browser sign-in is off");
                None
            }
            Err(error) => {
                log::warn!("account: browser sign-in is off: {error:#}");
                None
            }
        };
        Self {
            config,
            state: AccountState::Idle,
            cancel: None,
            task: None,
        }
    }
}

impl Account {
    /// Whether this run can sign in through the browser at all.
    pub fn offered(&self) -> bool {
        self.config.is_some()
    }

    pub fn state(&self) -> &AccountState {
        &self.state
    }

    pub fn waiting(&self) -> bool {
        matches!(self.state, AccountState::Waiting)
    }

    /// Opens the system browser on the Musicat sign-in and waits for it to come back. A new
    /// attempt replaces one still waiting, with a fresh port, state and verifier.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(config) = self.config.clone() else {
            return;
        };
        self.stop();
        let (cancel, cancelled) = oneshot::channel();
        self.cancel = Some(cancel);
        self.state = AccountState::Waiting;
        cx.notify();
        let pages = Pages {
            done: t!("login-browser-confirmed").to_string(),
            failed: t!("login-browser-unfinished").to_string(),
        };
        let io = Io::global(cx);
        self.task = Some(cx.spawn(async move |this, cx| {
            let attempt = match join(io.spawn(Attempt::begin(config))).await {
                Ok(attempt) => attempt,
                Err(error) => {
                    this.update(cx, |this, cx| this.settle(Err(error), cx)).ok();
                    return;
                }
            };
            let url = attempt.url().to_owned();
            if this.update(cx, |_, cx| cx.open_url(&url)).is_err() {
                return;
            }
            let finished = join(io.spawn(attempt.finish(pages, cancelled))).await;
            this.update(cx, |this, cx| this.settle(finished, cx)).ok();
        }));
    }

    /// Stops waiting for the browser. The attempt's port closes, and a callback that still
    /// arrives finds nothing listening.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.waiting() {
            return;
        }
        log::info!("account: browser sign-in cancelled");
        self.stop();
        self.state = AccountState::Idle;
        cx.notify();
    }

    /// Forgets the account this run signed in to.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.stop();
        self.state = AccountState::Idle;
        cx.notify();
    }

    fn stop(&mut self) {
        self.cancel = None;
        self.task = None;
    }

    fn settle(&mut self, finished: anyhow::Result<identity::Account>, cx: &mut Context<Self>) {
        self.cancel = None;
        self.task = None;
        self.state = match finished {
            Ok(account) => {
                // the person is in the browser, so the app comes forward to show the result
                cx.activate(true);
                AccountState::SignedIn(account)
            }
            Err(error) => {
                let problem = Problem::of(&error);
                if problem == Some(Problem::Cancelled) {
                    return;
                }
                log::warn!("account: browser sign-in failed: {error:#}");
                AccountState::Failed(problem)
            }
        };
        cx.notify();
    }
}
