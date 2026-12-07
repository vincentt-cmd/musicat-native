//! Runs the Musicat flow end to end without a window, through the same traits the app uses:
//! restore the kept sign-in or sign in, list the tracks the account may see, play one upload,
//! seek in it and read its Musicat lyrics.
//!
//! ```sh
//! cargo run --package musicat --example flow -- [track id or part of a title] [seek seconds] [no-lyrics]
//! ```
//!
//! `MUSICAT_SUPABASE_URL` and `MUSICAT_SUPABASE_KEY` name the project. With no kept sign-in it
//! signs in with `MUSICAT_EMAIL` and `MUSICAT_PASSWORD`. A third argument of `no-lyrics` leaves
//! the lyrics unasked, since asking can make Musicat look some up and store what it finds.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use music::equalizer::{Curve, EqualizerWriter};
use music::{
    Lyrics, LyricsProvider as _, LyricsQuery, MusicProvider as _, PlaybackConfig, PlaybackEvent,
    SignIn, TrackKey, Tuning,
};

/// How long the flow waits for the engine to say audio is reaching the output.
const PATIENCE: Duration = Duration::from_secs(45);
/// How much of the start is played before the seek.
const HEARD: Duration = Duration::from_secs(2);

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();
    let mut args = std::env::args().skip(1);
    let wanted = args.next().unwrap_or_default();
    let seek = args.next().and_then(|text| text.parse::<u64>().ok());
    let reads_lyrics = args.next().as_deref() != Some("no-lyrics");

    let provider = musicat::MusicatProvider::new();
    let session = match provider.restore().await? {
        Some(session) => {
            println!("sign-in: restored the kept session");
            session
        }
        None => {
            let method = SignIn::Credentials {
                server: String::new(),
                username: std::env::var("MUSICAT_EMAIL").context("MUSICAT_EMAIL is not set")?,
                password: std::env::var("MUSICAT_PASSWORD")
                    .context("MUSICAT_PASSWORD is not set")?,
            };
            let (_sender, input) = tokio::sync::mpsc::unbounded_channel();
            let session = provider.sign_in(method, Arc::new(|_| {}), input).await?;
            println!("sign-in: signed in with the password");
            session
        }
    };
    println!("account: {}", session.profile.display_name);

    let tracks = session.api.all_tracks().await?;
    println!("library: {} tracks", tracks.len());
    let needle = wanted.to_lowercase();
    let track = tracks
        .iter()
        .find(|track| track.has_id(&wanted))
        .or_else(|| {
            tracks
                .iter()
                .find(|track| track.name.to_lowercase().contains(&needle))
        })
        .context("no track matches")?;
    let id = track.id.clone().context("the track has no id")?;
    println!(
        "track: {id} | {} | {} | {} | {:.1}s",
        track.name,
        track.artists,
        track.album,
        track.duration.as_secs_f64()
    );

    let (player, mut events) = session.playback.start(PlaybackConfig {
        tuning: Tuning::default(),
        position_interval: Duration::from_millis(500),
        gain: 0.05,
        equalizer: EqualizerWriter::new(false, Curve::bands(&[])).reader(),
        meter: Default::default(),
        analyzer: Default::default(),
        vault: None,
    });
    let asked = Instant::now();
    player.load(&id, Duration::ZERO, false)?;
    let target = seek.map(Duration::from_secs).unwrap_or(track.duration / 2);
    let mut sought: Option<Instant> = None;
    let mut after_seek = 0;
    let mut landed = false;
    let deadline = Instant::now() + PATIENCE;
    while let Ok(Some(event)) = tokio::time::timeout_at(deadline.into(), events.next()).await {
        match &event {
            PlaybackEvent::Playing { at, .. } if sought.is_none() => {
                println!(
                    "play: audio from {:.2}s after {} ms",
                    at.as_secs_f64(),
                    asked.elapsed().as_millis()
                );
            }
            PlaybackEvent::Seeked { at, .. } => {
                let took = sought.map_or(0, |since| since.elapsed().as_millis());
                println!("seek: audio from {:.2}s after {took} ms", at.as_secs_f64());
                landed = true;
            }
            PlaybackEvent::Position { at, .. } if landed => {
                println!("position: {:.2}s", at.as_secs_f64());
                after_seek += 1;
                if after_seek >= 4 {
                    break;
                }
            }
            PlaybackEvent::Position { at, .. } if sought.is_none() && *at >= HEARD => {
                println!("position: {:.2}s", at.as_secs_f64());
                println!("seek: asking for {:.2}s", target.as_secs_f64());
                sought = Some(Instant::now());
                player.seek(target);
            }
            PlaybackEvent::Position { .. } => {}
            other => println!("event: {other:?}"),
        }
    }
    player.pause();
    if !reads_lyrics {
        println!("lyrics: not asked");
        return Ok(());
    }

    let lyrics = musicat::MusicatLyrics::new();
    let asked = Instant::now();
    let hits = lyrics
        .search(&LyricsQuery {
            title: track.name.clone(),
            artist: track.artists.to_string(),
            album: Some(track.album.to_string()),
            duration: track.duration,
            track: Some(TrackKey {
                provider: provider.slug(),
                kind: provider.kind(),
                id: id.to_string(),
            }),
        })
        .await?;
    let took = asked.elapsed().as_millis();
    match hits.first().map(|hit| &hit.lyrics) {
        None => println!("lyrics: none after {took} ms"),
        Some(Lyrics::Plain { text, .. }) => {
            println!(
                "lyrics: plain, {} lines after {took} ms",
                text.lines().count()
            )
        }
        Some(Lyrics::Synced { lines }) => {
            let worded = lines.iter().filter(|line| line.worded()).count();
            println!(
                "lyrics: synced, {} lines, {worded} with word times, after {took} ms",
                lines.len()
            );
            if let Some(index) = lyrics::active(lines, target) {
                let line = &lines[index];
                println!(
                    "lyrics at {:.2}s: line {index} from {:.2}s: {}",
                    target.as_secs_f64(),
                    line.start.as_secs_f64(),
                    line.text
                );
            }
        }
    }
    Ok(())
}
