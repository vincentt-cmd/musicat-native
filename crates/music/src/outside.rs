//! Playing songs of an outside service's public catalog beside the signed-in account.
//!
//! The service's own engine knows its songs by its own ids, while the app knows them as
//! [`TrackId::Outside`]. [`route`] wraps the engine so each call reaches it with the song's exact
//! id and each event comes back naming the outside song, and so nothing it says is taken as being
//! about the signed-in account.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context as _, Result};
use async_trait::async_trait;

use crate::{
    Fraction, PlaybackConfig, PlaybackEvent, PlaybackEvents, PlaybackFactory, Player, Spectrum,
    TrackId, Tuning,
};

/// The song the engine was last asked to load, shared by a routed player and its events, so a
/// refusal that names no song can be pinned on the one that was asked for.
type Asked = Arc<Mutex<Option<TrackId>>>;

/// Builds players of `service`'s outside songs from the engine `inner` builds.
pub fn route(service: &'static str, inner: Arc<dyn PlaybackFactory>) -> Arc<dyn PlaybackFactory> {
    Arc::new(Routed { service, inner })
}

struct Routed {
    service: &'static str,
    inner: Arc<dyn PlaybackFactory>,
}

impl PlaybackFactory for Routed {
    fn start(&self, config: PlaybackConfig) -> (Box<dyn Player>, Box<dyn PlaybackEvents>) {
        let (player, events) = self.inner.start(config);
        let asked = Asked::default();
        (
            Box::new(RoutedPlayer {
                service: self.service,
                inner: player,
                asked: asked.clone(),
            }),
            Box::new(RoutedEvents {
                service: self.service,
                inner: events,
                asked,
            }),
        )
    }

    /// Nothing outside is downloaded: a guest catalog belongs to no library to keep songs for.
    fn downloads(&self) -> bool {
        false
    }
}

/// An engine of the outside service, taking outside songs of that service only.
struct RoutedPlayer {
    service: &'static str,
    inner: Box<dyn Player>,
    asked: Asked,
}

impl RoutedPlayer {
    /// The engine's own id for `id`, refusing a song of any other service or of the account.
    fn inside(&self, id: &TrackId) -> Result<TrackId> {
        match id.service() == Some(self.service) {
            true => id
                .inside()
                .context("cannot route a song with no outside id"),
            false => anyhow::bail!(
                "the {} engine plays only its own outside songs",
                self.service
            ),
        }
    }

    fn remember(&self, id: &TrackId) {
        if let Ok(mut asked) = self.asked.lock() {
            *asked = Some(id.clone());
        }
    }
}

impl Player for RoutedPlayer {
    fn load(&self, track_id: &TrackId, at: Duration, seamless: bool) -> Result<()> {
        let inside = self.inside(track_id)?;
        self.remember(track_id);
        self.inner.load(&inside, at, seamless)
    }

    fn load_paused_at(&self, track_id: &TrackId, at: Duration) -> Result<()> {
        let inside = self.inside(track_id)?;
        self.remember(track_id);
        self.inner.load_paused_at(&inside, at)
    }

    fn preload(&self, track_id: &TrackId, segue: bool) -> Result<()> {
        self.inner.preload(&self.inside(track_id)?, segue)
    }

    fn unline(&self) {
        self.inner.unline();
    }

    fn play(&self) {
        self.inner.play();
    }

    fn pause(&self) {
        self.inner.pause();
    }

    fn stop(&self) {
        self.inner.stop();
    }

    fn seek(&self, position: Duration) {
        self.inner.seek(position);
    }

    fn set_gain(&self, gain: f32) {
        self.inner.set_gain(gain);
    }

    fn retune(&self, tuning: Tuning) -> bool {
        self.inner.retune(tuning)
    }

    fn keeps_device(&self) -> bool {
        self.inner.keeps_device()
    }

    fn takes_device_at_start(&self) -> bool {
        self.inner.takes_device_at_start()
    }

    fn spectrum(&self) -> Option<Spectrum> {
        self.inner.spectrum()
    }

    // The collection, lineup, repeat and download calls are left out: they speak of the
    // account's songs and services, which this engine knows nothing of.
    fn download(
        &self,
        _track_id: &TrackId,
        _progress: Fraction,
    ) -> futures::future::BoxFuture<'static, Result<()>> {
        Box::pin(async { Err(anyhow::anyhow!("an outside song is never downloaded")) })
    }
}

/// The outside engine's events, each naming the outside song it is about.
struct RoutedEvents {
    service: &'static str,
    inner: Box<dyn PlaybackEvents>,
    asked: Asked,
}

#[async_trait]
impl PlaybackEvents for RoutedEvents {
    async fn next(&mut self) -> Option<PlaybackEvent> {
        loop {
            let event = self.inner.next().await?;
            let asked = self.asked.lock().ok().and_then(|asked| asked.clone());
            if let Some(event) = outward(self.service, event, asked) {
                return Some(event);
            }
        }
    }
}

/// What an event of the outside engine means to the app, or `None` when it means nothing.
///
/// A refusal of the engine as a whole, such as a song that wants a signed-in listener, is about
/// the song that was asked for and no other: it fails that song, so the listener hears why and
/// the queue moves on, and it never stops the signed-in account's own songs. A command from
/// another app of the service has no place here.
fn outward(service: &str, event: PlaybackEvent, asked: Option<TrackId>) -> Option<PlaybackEvent> {
    let out = |id: Option<TrackId>| {
        id.and_then(|id| Some(TrackId::outside(service, id.into_provider()?)))
    };
    Some(match event {
        PlaybackEvent::Loading { id, at } => PlaybackEvent::Loading { id: out(id), at },
        PlaybackEvent::Playing { id, at } => PlaybackEvent::Playing { id: out(id), at },
        PlaybackEvent::Paused { id, at } => PlaybackEvent::Paused { id: out(id), at },
        PlaybackEvent::Position { id, at } => PlaybackEvent::Position { id: out(id), at },
        PlaybackEvent::Seeked { id, at } => PlaybackEvent::Seeked { id: out(id), at },
        PlaybackEvent::Length { id, duration } => PlaybackEvent::Length {
            id: out(id),
            duration,
        },
        PlaybackEvent::Downloaded { id } => PlaybackEvent::Downloaded { id: out(id) },
        PlaybackEvent::Titled { id, title } => PlaybackEvent::Titled { id: out(id), title },
        PlaybackEvent::Ended { id } => PlaybackEvent::Ended { id: out(id) },
        PlaybackEvent::SteppedBack { id } => PlaybackEvent::SteppedBack { id: out(id) },
        PlaybackEvent::Unavailable { id, timed_out } => PlaybackEvent::Unavailable {
            id: out(id).or(asked),
            timed_out,
        },
        PlaybackEvent::Throttled { id } => PlaybackEvent::Throttled {
            id: out(id).or(asked),
        },
        PlaybackEvent::Refused
        | PlaybackEvent::Gated
        | PlaybackEvent::Unsubscribed { .. }
        | PlaybackEvent::Blocked => PlaybackEvent::Unavailable {
            id: Some(asked?),
            timed_out: false,
        },
        PlaybackEvent::OutputChanged { heard } => PlaybackEvent::OutputChanged {
            heard: heard.and_then(|(id, at)| Some((out(Some(id))?, at))),
        },
        PlaybackEvent::Signal { id, track } => PlaybackEvent::Signal {
            id: out(Some(id))?,
            track,
        },
        PlaybackEvent::Commanded(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> TrackId {
        TrackId::Provider(id.to_owned())
    }

    #[test]
    fn events_name_the_outside_song() {
        let event = outward(
            "youtube",
            PlaybackEvent::Playing {
                id: Some(video("dQw4w9WgXcQ")),
                at: Duration::ZERO,
            },
            None,
        );
        assert!(matches!(
            event,
            Some(PlaybackEvent::Playing { id: Some(id), .. })
                if id == TrackId::outside("youtube", "dQw4w9WgXcQ")
        ));
    }

    /// A song that wants a signed-in listener fails on its own, rather than refusing every song
    /// of the signed-in account the way the account's own engine refusing would.
    #[test]
    fn a_refusal_fails_only_the_song_asked_for() {
        let asked = TrackId::outside("youtube", "abc");
        for refusal in [
            PlaybackEvent::Gated,
            PlaybackEvent::Refused,
            PlaybackEvent::Blocked,
            PlaybackEvent::Unsubscribed { upgrade: "" },
        ] {
            let event = outward("youtube", refusal, Some(asked.clone()));
            assert!(matches!(
                event,
                Some(PlaybackEvent::Unavailable { id: Some(ref id), timed_out: false }) if *id == asked
            ));
        }
        assert!(outward("youtube", PlaybackEvent::Gated, None).is_none());
    }

    #[test]
    fn the_engine_takes_only_its_own_services_songs() {
        let player = RoutedPlayer {
            service: "youtube",
            inner: Box::new(Silent),
            asked: Asked::default(),
        };
        assert_eq!(
            player.inside(&TrackId::outside("youtube", "abc")).unwrap(),
            video("abc")
        );
        assert!(player.inside(&video("abc")).is_err());
        assert!(player.inside(&TrackId::outside("other", "abc")).is_err());
    }

    struct Silent;

    impl Player for Silent {
        fn load(&self, _: &TrackId, _: Duration, _: bool) -> Result<()> {
            Ok(())
        }
        fn load_paused_at(&self, _: &TrackId, _: Duration) -> Result<()> {
            Ok(())
        }
        fn preload(&self, _: &TrackId, _: bool) -> Result<()> {
            Ok(())
        }
        fn play(&self) {}
        fn pause(&self) {}
        fn seek(&self, _: Duration) {}
        fn set_gain(&self, _: f32) {}
    }
}
