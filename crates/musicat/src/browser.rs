//! The Musicat account signed in through the system browser, for a build that names the Musicat
//! application's public client. It keeps one account in the keychain and reaches the Musicat API
//! with that account's bearer token.

use std::sync::{Mutex, MutexGuard};

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use identity::{Account, Attempt, Config, Pages, Problem};
use music::{
    InputSource, MUSICAT_ACCOUNT, MediaKind, MusicProvider, PromptSink, ProviderSession, SignIn,
    SignInFailure, SignInProblem, SignInPrompt,
};
use tokio::sync::oneshot;

/// The Musicat account behind the browser sign-in.
pub struct BrowserProvider {
    config: Config,
    pages: fn() -> Pages,
    /// The newest sign-in, shared with [`MusicProvider::abandon`] so a cancel and the keeping
    /// of its account never cross.
    pending: Mutex<Pending>,
}

/// Where the newest sign-in stands, as far as cancelling it is concerned.
#[derive(Default)]
struct Pending {
    /// Counts sign-ins, so an older one that finishes late sees it has been overtaken.
    serial: u64,
    /// Whether the app cancelled it. Nothing is kept once it is.
    abandoned: bool,
    /// Whether it has kept its account, which a cancel that comes after that must forget.
    kept: bool,
}

impl BrowserProvider {
    /// A provider that signs in with `config`. `pages` gives the text of the pages the browser
    /// lands on once the sign-in comes back, resolved in the app's language at that moment.
    pub fn new(config: Config, pages: fn() -> Pages) -> Self {
        Self {
            config,
            pages,
            pending: Mutex::default(),
        }
    }

    fn pending(&self) -> MutexGuard<'_, Pending> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[async_trait]
impl MusicProvider for BrowserProvider {
    fn name(&self) -> &'static str {
        crate::NAME
    }

    /// It differs from the legacy provider's, so the two never share stored settings.
    fn slug(&self) -> &'static str {
        MUSICAT_ACCOUNT
    }

    fn sign_in_options(&self) -> Vec<SignIn> {
        vec![SignIn::Default]
    }

    /// The Musicat API keeps no likes yet, so no heart shows for anything.
    fn saves(&self, _kind: MediaKind) -> bool {
        false
    }

    fn stored(&self) -> bool {
        Account::stored_id(&self.config).is_some()
    }

    /// The account's id in the Musicat API, read from the keychain.
    fn stored_account(&self) -> Option<String> {
        Account::stored_id(&self.config)
    }

    /// The Musicat API's host.
    fn reach(&self) -> Option<String> {
        let url = reqwest::Url::parse(&self.config.api).ok()?;
        url.host_str().map(str::to_owned)
    }

    async fn restore(&self) -> Result<Option<ProviderSession>> {
        let account = Account::restore(&self.config).await.map_err(failure)?;
        Ok(account.map(|account| crate::api::session(account, self.config.clone())))
    }

    /// Opens the Musicat sign-in in the browser and waits for it to come back. The app closing
    /// the input cancels the wait, and a cancelled sign-in keeps nothing: the account is kept
    /// only under the lock [`MusicProvider::abandon`] takes, and only if it has not cancelled.
    async fn sign_in(
        &self,
        method: SignIn,
        prompt: PromptSink,
        mut input: InputSource,
    ) -> Result<ProviderSession> {
        anyhow::ensure!(
            method == SignIn::Default,
            "the Musicat account signs in in the browser"
        );
        let serial = {
            let mut pending = self.pending();
            pending.serial += 1;
            pending.abandoned = false;
            pending.kept = false;
            pending.serial
        };
        let pages = (self.pages)();
        let attempt = tokio::select! {
            biased;
            () = closed(&mut input) => return Err(cancelled()),
            attempt = Attempt::begin(self.config.clone()) => attempt.map_err(failure)?,
        };
        prompt(SignInPrompt::Url(attempt.url().to_owned()));
        // the sender stays alive for the wait, since dropping it cancels the attempt
        let (_cancel, waiting) = oneshot::channel();
        let account = tokio::select! {
            biased;
            () = closed(&mut input) => return Err(cancelled()),
            account = attempt.finish(pages, waiting) => account.map_err(failure)?,
        };
        let mut pending = self.pending();
        // a cancel may land after the wait finished and before the input was seen closed
        if pending.abandoned || pending.serial != serial {
            return Err(cancelled());
        }
        account.persist(&self.config)?;
        pending.kept = true;
        drop(pending);
        Ok(crate::api::session(account, self.config.clone()))
    }

    /// Cancels the sign-in under way. One that already kept its account, because the app
    /// cancelled after it finished but before taking it, forgets that account again, since
    /// keeping it replaced whatever was kept before.
    fn abandon(&self) {
        let mut pending = self.pending();
        pending.abandoned = true;
        if !std::mem::take(&mut pending.kept) {
            return;
        }
        if let Err(error) = Account::forget(&self.config) {
            log::warn!("musicat: cannot forget the cancelled browser sign-in: {error:#}");
        }
    }

    fn sign_out(&self) {
        if let Err(error) = self.try_sign_out() {
            log::warn!("musicat: cannot forget the browser sign-in: {error:#}");
        }
    }

    /// Ends the account for this run even when the keychain keeps its entry, which the error
    /// reports. Trying again removes the entry once the keychain lets it.
    fn try_sign_out(&self) -> Result<()> {
        Account::forget(&self.config)
    }
}

/// Waits until the app closes the sign-in's input, which is how it says the listener cancelled.
async fn closed(input: &mut InputSource) {
    while input.recv().await.is_some() {}
}

fn cancelled() -> anyhow::Error {
    anyhow!(Problem::Cancelled).context(SignInFailure(SignInProblem::Cancelled))
}

/// The browser sign-in's error, with the sign-in problem the app shows for it.
fn failure(error: anyhow::Error) -> anyhow::Error {
    let problem = match Problem::of(&error) {
        Some(Problem::Cancelled | Problem::Declined) => SignInProblem::Cancelled,
        Some(Problem::Unreachable) => SignInProblem::Network,
        Some(Problem::Refused) => SignInProblem::Refused,
        Some(Problem::Rejected) => SignInProblem::Credentials,
        Some(Problem::TimedOut) | None => return error,
    };
    error.context(SignInFailure(problem))
}

#[cfg(test)]
mod tests {
    use anyhow::anyhow;
    use identity::Problem;
    use music::{SignInFailure, SignInProblem};

    use super::failure;

    fn problem(error: &anyhow::Error) -> Option<SignInProblem> {
        error
            .downcast_ref::<SignInFailure>()
            .map(|failure| failure.0)
    }

    /// A restore of a stored account that meets a Musicat API answering 503 reads as a lost
    /// network, so the app keeps the account and carries on offline instead of dropping it.
    /// The text alone does not read as offline, so the mapping is what keeps it.
    #[test]
    fn an_unavailable_api_reads_as_a_lost_network() {
        let error = anyhow!("the Musicat API answered 503 Service Unavailable")
            .context(Problem::Unreachable);
        assert!(!music::trouble::offline(&format!("{error:#}")));
        assert_eq!(problem(&failure(error)), Some(SignInProblem::Network));
    }

    #[test]
    fn a_rejected_sign_in_reads_as_stale_credentials() {
        let error = anyhow!("cannot read the Musicat API's account").context(Problem::Rejected);
        assert_eq!(problem(&failure(error)), Some(SignInProblem::Credentials));
    }
}
