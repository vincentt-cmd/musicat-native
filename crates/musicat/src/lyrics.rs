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

/// Asks Musicat for the lyrics it keeps for one of its tracks, in the `v: 2` shape Musicat
/// Desktop reads. Any other track, or no kept sign-in, gets no answer.
#[derive(Default)]
pub struct MusicatLyrics;

/// The media function's answer. `lyrics` is `null` both while nothing has been found yet and
/// when nothing ever will be, since the answer carries no status.
#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    lyrics: Option<Text>,
    #[serde(default)]
    source: Option<Source>,
}

/// The text as its source sent it, with the timing inside the text: `[mm:ss.xx]` lines,
/// `<mm:ss.xx>` words, or TTML `begin` and `end`.
#[derive(Deserialize)]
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
        Self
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
        let Some(track) = query.key_for(SLUG) else {
            return Ok(Vec::new());
        };
        let Some(client) = MusicatClient::kept(track.provider) else {
            return Ok(Vec::new());
        };
        let body = serde_json::json!({ "action": "lyrics", "trackId": track.id, "v": 2 });
        let response = client.media(body).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(Vec::new());
        }
        let answer: Answer = checked(response, "lyrics")
            .await?
            .json()
            .await
            .context("cannot read the musicat lyrics")?;
        let Some(text) = answer.lyrics else {
            log::debug!("lyrics: musicat has none for {} yet", track.id);
            return Ok(Vec::new());
        };
        let (lyrics, writers) = read(&text)?;
        if let Some(source) = &answer.source {
            log::debug!(
                "lyrics: musicat answered {} as {} timed by {}, from {} credited to {}",
                track.id,
                text.format,
                text.timing,
                source.provider,
                source.credit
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

    #[test]
    fn plain_text_stays_plain() {
        let (lyrics, _) = read(&text("plain", "one\ntwo")).unwrap();
        assert!(!lyrics.synced());
        assert!(!lyrics.is_empty());
    }
}
