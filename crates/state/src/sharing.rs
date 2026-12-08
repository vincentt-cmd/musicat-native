//! The owner sharing every private song of their library with the other accounts signed in to
//! it, in one go. The count comes from the service each time, never from the library loaded
//! here, and the share is one change on the service over the songs that count covered.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use gpui::{Context, Entity, Task};
use music::features::{LibrarySharing, PrivateSongs};

use crate::{Io, Library, Session, SessionEvent, Shelf, Step, Uploads};

/// How long after an upload reaches the library the private songs are counted again, so a
/// queue that finishes many in a row asks once rather than once for each.
const RECOUNT_AFTER_UPLOAD: Duration = Duration::from_secs(5);

/// How the last share the owner asked for ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareOutcome {
    /// The service changed this many songs.
    Shared(u64),
    /// The service answered but changed none of the songs counted, as it does when it does not
    /// let this account change them.
    Unchanged,
    /// The service could not be reached or refused, and nothing is known to have changed.
    Failed,
}

/// The owner's private songs and sharing them. It holds and offers nothing unless the signed-in
/// account may share its library.
pub struct Sharing {
    session: Entity<Session>,
    library: Entity<Library>,
    io: Io,
    /// The last count, cleared whenever the account changes.
    counted: Option<PrivateSongs>,
    /// Set when the last count failed, until the next one answers.
    count_failed: bool,
    outcome: Option<ShareOutcome>,
    count_task: Option<Task<()>>,
    share_task: Option<Task<()>>,
    recount_task: Option<Task<()>>,
    /// Moves on with every change of account, so an answer asked for under one account is never
    /// applied under the next.
    epoch: u64,
    /// The uploads of this run that reached the library, so a new one can be noticed.
    uploaded: usize,
}

impl Sharing {
    pub fn new(
        session: Entity<Session>,
        library: Entity<Library>,
        uploads: Entity<Uploads>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn => {
                this.reset(cx);
                this.count(cx);
            }
            SessionEvent::Reconnected => this.count(cx),
            SessionEvent::SignedOut => this.reset(cx),
            SessionEvent::WentOffline | SessionEvent::LocalChanged => {}
        })
        .detach();
        cx.observe(&uploads, |this, uploads, cx| {
            let uploaded = uploads
                .read(cx)
                .items()
                .iter()
                .filter(|item| matches!(item.step, Step::Done { .. }))
                .count();
            let more = uploaded > this.uploaded;
            this.uploaded = uploaded;
            if more {
                this.recount_soon(cx);
            }
        })
        .detach();
        let mut sharing = Self {
            session,
            library,
            io,
            counted: None,
            count_failed: false,
            outcome: None,
            count_task: None,
            share_task: None,
            recount_task: None,
            epoch: 0,
            uploaded: 0,
        };
        sharing.count(cx);
        sharing
    }

    /// Whether the signed-in account may share its library, which is what shows the control.
    pub fn available(&self, cx: &gpui::App) -> bool {
        self.feature(cx).is_some()
    }

    /// The last count of the private songs, `None` before the first one answers.
    pub fn counted(&self) -> Option<PrivateSongs> {
        self.counted
    }

    pub fn counting(&self) -> bool {
        self.count_task.is_some()
    }

    pub fn count_failed(&self) -> bool {
        self.count_failed
    }

    pub fn sharing(&self) -> bool {
        self.share_task.is_some()
    }

    pub fn outcome(&self) -> Option<ShareOutcome> {
        self.outcome
    }

    /// Whether a share can start now: the private songs were counted, there are some, and no
    /// count or share is under way.
    pub fn can_share(&self) -> bool {
        !self.sharing() && !self.counting() && self.counted.is_some_and(|counted| counted.count > 0)
    }

    /// Shares every private song the last count covered. A second press while one runs, or
    /// before a count, does nothing.
    pub fn share(&mut self, cx: &mut Context<Self>) {
        if !self.can_share() {
            return;
        }
        let (Some(feature), Some(counted)) = (self.feature(cx), self.counted) else {
            return;
        };
        let Some(through) = counted.newest else {
            return;
        };
        self.outcome = None;
        let epoch = self.epoch;
        self.share_task = Some(self.io.load(
            async move { feature.share_private_songs(through).await },
            move |this: &mut Self, shared: Result<u64>, cx| {
                if this.epoch != epoch {
                    return;
                }
                this.share_task = None;
                if let Err(error) = &shared {
                    log::warn!("sharing: cannot share the private songs: {error:#}");
                }
                let outcome = judged(counted.count, shared.ok());
                this.outcome = Some(outcome);
                if let ShareOutcome::Shared(_) = outcome {
                    this.library
                        .update(cx, |library, cx| library.refresh(Shelf::Streaming, cx));
                }
                // what is still private now, whatever the answer said
                this.count(cx);
                cx.notify();
            },
            cx,
        ));
        cx.notify();
    }

    /// Counts the private songs again, as after a count that failed.
    pub fn recount(&mut self, cx: &mut Context<Self>) {
        if !self.counting() {
            self.count(cx);
        }
    }

    fn feature(&self, cx: &gpui::App) -> Option<Arc<dyn LibrarySharing>> {
        self.session
            .read(cx)
            .features_of(Shelf::Streaming)
            .get::<dyn LibrarySharing>()
    }

    /// Asks the service how many songs are private now. A count asked while a share runs waits
    /// for the share, which counts again as it ends.
    fn count(&mut self, cx: &mut Context<Self>) {
        let Some(feature) = self.feature(cx) else {
            return self.reset(cx);
        };
        if self.sharing() {
            return;
        }
        self.recount_task = None;
        let epoch = self.epoch;
        self.count_task = Some(self.io.load(
            async move { feature.private_songs().await },
            move |this: &mut Self, counted: Result<PrivateSongs>, cx| {
                if this.epoch != epoch {
                    return;
                }
                this.count_task = None;
                match counted {
                    Ok(counted) => {
                        this.counted = Some(counted);
                        this.count_failed = false;
                    }
                    Err(error) => {
                        log::warn!("sharing: cannot count the private songs: {error:#}");
                        this.count_failed = true;
                    }
                }
                cx.notify();
            },
            cx,
        ));
        cx.notify();
    }

    /// Counts again a little after an upload reached the library.
    fn recount_soon(&mut self, cx: &mut Context<Self>) {
        if self.recount_task.is_some() || self.feature(cx).is_none() {
            return;
        }
        self.recount_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RECOUNT_AFTER_UPLOAD).await;
            this.update(cx, |this, cx| {
                this.recount_task = None;
                this.count(cx);
            })
            .ok();
        }));
    }

    /// Forgets everything of the account before, and anything still on its way for it.
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.epoch += 1;
        self.counted = None;
        self.count_failed = false;
        self.outcome = None;
        self.count_task = None;
        self.share_task = None;
        self.recount_task = None;
        cx.notify();
    }
}

/// How a share ended, given how many songs were counted and how many the service said it
/// changed, `None` when it gave no answer. Changing none of a count of some is not a success:
/// row-level security answers an account it does not let change a row that way.
fn judged(counted: u64, shared: Option<u64>) -> ShareOutcome {
    match shared {
        None => ShareOutcome::Failed,
        Some(0) if counted > 0 => ShareOutcome::Unchanged,
        Some(shared) => ShareOutcome::Shared(shared),
    }
}

#[cfg(test)]
mod tests {
    use super::{ShareOutcome, judged};

    /// A share is a success only when the service says it changed songs. One that changed none
    /// of the songs counted was turned away, and one that gave no answer failed.
    #[test]
    fn a_share_succeeds_only_on_songs_changed() {
        assert_eq!(judged(9000, Some(9000)), ShareOutcome::Shared(9000));
        assert_eq!(judged(9000, Some(0)), ShareOutcome::Unchanged);
        assert_eq!(judged(9000, None), ShareOutcome::Failed);
        // songs made private since the count, or shared elsewhere, change the number
        assert_eq!(judged(10, Some(12)), ShareOutcome::Shared(12));
        assert_eq!(judged(10, Some(7)), ShareOutcome::Shared(7));
    }
}
