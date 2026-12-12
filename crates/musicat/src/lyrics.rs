use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use lyrics::{lrc, ttml};
use music::{Lyrics, LyricsHit, LyricsProvider, LyricsQuery, TrackKey};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::client::{MusicatClient, checked};
use crate::{NAME, SLUG};

/// The same tier as lyrics read from a local file, since Musicat has already chosen the text
/// for exactly this upload.
const TRUST: u32 = 100;

/// How long a track Musicat said it was still looking for is asked about as a recheck. Past it,
/// the next ask is a fresh one again.
const RECHECK_WINDOW: Duration = Duration::from_secs(30 * 60);

/// Asks Musicat for the lyrics it keeps for one of its tracks, in the `v: 2` shape Musicat
/// Desktop reads. Any other track, or no kept sign-in, gets no answer.
#[derive(Default)]
pub struct MusicatLyrics {
    /// The tracks Musicat last said it was still looking for, and when. Asking about one of
    /// them again is a recheck, which reads what Musicat has without starting a lookup again.
    waiting: Mutex<HashMap<String, Instant>>,
    /// Whether the account signs in through the browser, which has no legacy sign-in to ask
    /// with. The source then still keeps a Musicat track from every other lookup, but asks
    /// Musicat nothing.
    browser: bool,
}

/// The media function's answer. `status` says what a missing text means: `pending` while
/// Musicat is still looking, `none` once nothing is coming. An older function sends no status,
/// and its `null` is read as nothing found, which is all it can say.
#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    lyrics: Option<Text>,
    #[serde(default)]
    source: Option<Source>,
}

/// What one answer comes to for the panel.
#[derive(Debug, PartialEq)]
enum Outcome {
    Found(Text),
    Pending,
    Missing,
}

impl Answer {
    fn outcome(self) -> Outcome {
        match (self.lyrics, self.status.as_deref()) {
            (Some(text), _) => Outcome::Found(text),
            (None, Some("pending")) => Outcome::Pending,
            (None, _) => Outcome::Missing,
        }
    }
}

/// The text as its source sent it, with the timing inside the text: `[mm:ss.xx]` lines,
/// `<mm:ss.xx>` words, or TTML `begin` and `end`.
#[derive(Debug, PartialEq, Deserialize)]
struct Text {
    #[serde(default)]
    format: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    timing: String,
}

#[derive(Deserialize)]
struct Source {
    #[serde(default)]
    provider: String,
    #[serde(default)]
    credit: String,
}

impl MusicatLyrics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks the source as belonging to a browser account: it still claims a Musicat track
    /// alone, but never reads the legacy sign-in to search.
    pub fn browser(mut self, browser: bool) -> Self {
        self.browser = browser;
        self
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, HashMap<String, Instant>> {
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether asking about `id` now is a recheck of a lookup Musicat is still running.
    fn rechecks(&self, id: &str) -> bool {
        let mut waiting = self.waiting();
        waiting.retain(|_, since| since.elapsed() < RECHECK_WINDOW);
        waiting.contains_key(id)
    }
}

/// Reads the text by the format Musicat names, into lines, words and their times. Returns the
/// lyrics and whoever a TTML sheet credits as writers.
fn read(text: &Text) -> Result<(Lyrics, Vec<String>)> {
    let body = text.text.trim_start_matches('\u{feff}');
    Ok(match text.format.as_str() {
        "ttml" => {
            let sheet = ttml::parse(body)?;
            (sheet.lyrics, sheet.writers)
        }
        "lrc" | "elrc" => {
            let lines = lrc::parse(body);
            match lines.is_empty() {
                true => (lyrics::plain(lrc::untagged(body)), Vec::new()),
                false => (
                    Lyrics::Synced {
                        lines: lines.into(),
                    },
                    Vec::new(),
                ),
            }
        }
        _ => (lyrics::plain(body), Vec::new()),
    })
}

#[async_trait]
impl LyricsProvider for MusicatLyrics {
    fn name(&self) -> &'static str {
        NAME
    }

    /// Musicat decides which of its uploads may be looked up elsewhere, and does that looking
    /// up itself, so a Musicat track is asked about here and nowhere else.
    fn sole(&self, track: &TrackKey) -> bool {
        music::credentials::kind(track.provider) == SLUG
    }

    async fn search(&self, query: &LyricsQuery) -> Result<Vec<LyricsHit>> {
        if self.browser {
            return Ok(Vec::new());
        }
        let Some(track) = query.key_for(SLUG) else {
            return Ok(Vec::new());
        };
        let Some(client) = MusicatClient::kept(track.provider) else {
            return Ok(Vec::new());
        };
        let recheck = self.rechecks(&track.id);
        let body = serde_json::json!({
            "action": "lyrics",
            "trackId": track.id,
            "v": 2,
            "recheck": recheck,
        });
        let response = client.media(body).await?;
        if response.status() == StatusCode::NOT_FOUND {
            self.waiting().remove(&track.id);
            return Ok(Vec::new());
        }
        let answer: Answer = checked(response, "lyrics")
            .await?
            .json()
            .await
            .context("cannot read the musicat lyrics")?;
        let source = answer
            .source
            .as_ref()
            .map(|source| format!("from {} credited to {}", source.provider, source.credit));
        let text = match answer.outcome() {
            Outcome::Found(text) => text,
            Outcome::Pending => {
                log::debug!(
                    "lyrics: musicat is still looking for {} (recheck {recheck})",
                    track.id
                );
                self.waiting().insert(track.id.clone(), Instant::now());
                return Err(music::LyricsPending.into());
            }
            Outcome::Missing => {
                log::debug!(
                    "lyrics: musicat has none for {} (recheck {recheck})",
                    track.id
                );
                self.waiting().remove(&track.id);
                return Ok(Vec::new());
            }
        };
        self.waiting().remove(&track.id);
        let (lyrics, writers) = read(&text)?;
        if let Some(source) = source {
            log::debug!(
                "lyrics: musicat answered {} as {} timed by {}, {source} (recheck {recheck})",
                track.id,
                text.format,
                text.timing,
            );
        }
        if lyrics.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![LyricsHit {
            source: NAME,
            trust: TRUST,
            lyrics,
            instrumental: false,
            title: query.title.clone(),
            artist: query.artist.clone(),
            album: query.album.clone(),
            duration: (!query.duration.is_zero()).then_some(query.duration),
            writers,
        }])
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn text(format: &str, body: &str) -> Text {
        Text {
            format: format.to_owned(),
            text: body.to_owned(),
            timing: String::new(),
        }
    }

    #[test]
    fn line_timed_text_keeps_its_times() {
        let (lyrics, _) = read(&text("lrc", "[00:01.50]one\n[00:04.00]two")).unwrap();
        let Lyrics::Synced { lines } = lyrics else {
            panic!("expected synced lyrics");
        };
        assert_eq!(lines[0].start, Duration::from_millis(1500));
        assert_eq!(lines[1].text, "two");
    }

    #[test]
    fn word_timed_text_keeps_its_words() {
        let body = "[00:01.00]<00:01.00>one <00:01.50>two <00:02.00>";
        let (lyrics, _) = read(&text("elrc", body)).unwrap();
        assert!(lyrics.worded());
    }

    fn answer(json: &str) -> Outcome {
        serde_json::from_str::<Answer>(json).unwrap().outcome()
    }

    #[test]
    fn a_missing_text_is_pending_only_when_musicat_says_so() {
        assert_eq!(
            answer(r#"{"v":2,"status":"pending","lyrics":null,"source":null}"#),
            Outcome::Pending
        );
        assert_eq!(
            answer(r#"{"v":2,"status":"none","lyrics":null,"source":null}"#),
            Outcome::Missing
        );
        // an older function sends no status, and its null is all it can say
        assert_eq!(
            answer(r#"{"v":2,"lyrics":null,"source":null}"#),
            Outcome::Missing
        );
        let found = answer(
            r#"{"v":2,"status":"ready","lyrics":{"format":"lrc","text":"[00:01.00]one","timing":"line"},"source":null}"#,
        );
        assert!(matches!(found, Outcome::Found(text) if text.format == "lrc"));
    }

    #[test]
    fn a_track_musicat_still_looks_for_is_asked_about_as_a_recheck() {
        let source = MusicatLyrics::new();
        assert!(!source.rechecks("a"));
        source.waiting().insert("a".to_owned(), Instant::now());
        assert!(source.rechecks("a") && !source.rechecks("b"));
        source
            .waiting()
            .insert("b".to_owned(), Instant::now() - RECHECK_WINDOW);
        assert!(!source.rechecks("b"), "an old wait is asked about afresh");
    }

    #[test]
    fn plain_text_stays_plain() {
        let (lyrics, _) = read(&text("plain", "one\ntwo")).unwrap();
        assert!(!lyrics.synced());
        assert!(!lyrics.is_empty());
    }
}
