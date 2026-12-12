use anyhow::Result;
use async_trait::async_trait;
use music::{LyricsHit, LyricsProvider, LyricsQuery, TrackKey};

use crate::{NAME, SLUG};

/// Keeps a track of the retired Musicat project from every other lyrics source. Musicat decided
/// which of its uploads could be looked up elsewhere, so such a track is still claimed here
/// alone, and answered with nothing, since the project is no longer asked.
#[derive(Default)]
pub struct MusicatLyrics;

impl MusicatLyrics {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl LyricsProvider for MusicatLyrics {
    fn name(&self) -> &'static str {
        NAME
    }

    /// A Musicat track is asked about here and nowhere else.
    fn sole(&self, track: &TrackKey) -> bool {
        music::credentials::kind(track.provider) == SLUG
    }

    async fn search(&self, _query: &LyricsQuery) -> Result<Vec<LyricsHit>> {
        Ok(Vec::new())
    }
}
