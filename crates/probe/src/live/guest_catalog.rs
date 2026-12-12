use anyhow::{Context as _, Result, bail};
use std::collections::HashSet;

use music::features::ShelfPicks;
use music::{GenreItem, HomeFeed, Track};
use youtube::YouTubeProvider;

/// A query any catalogue answers with many songs.
const QUERY: &str = "love song";

/// Reads the Home feed and a song search through the credential-free public session that a
/// composing provider borrows, and checks that both come back non-empty with playable ids.
/// Every lot of the feed carries the whole feed so far, so only the last one is counted. A guest
/// gets no Quick picks of its own, so Home draws them from the playable shelf songs, each once.
#[tokio::test]
#[ignore = "reads the live public YouTube Music catalog as a guest, with no credentials"]
async fn youtube_guest_reads_home_and_search() -> Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();
    let session = YouTubeProvider::new().public_session();
    if !session.features.has::<ShelfPicks>() {
        bail!("the public session does not let Home take Quick picks from its shelves");
    }

    let mut feed = session
        .api
        .home_paged()
        .await
        .context("cannot start the guest home feed")?;
    let mut last = None;
    while let Some(part) = feed.recv().await {
        last = Some(part.context("the guest home feed failed")?);
    }
    let HomeFeed {
        listen_again,
        quick_picks,
        sections,
    } = last.context("the guest home feed sent nothing")?;
    for section in &sections {
        let kinds = section.items.iter().fold([0; 5], |mut kinds, item| {
            kinds[match item {
                GenreItem::Track(_) => 0,
                GenreItem::Album(_) => 1,
                GenreItem::Playlist(_) => 2,
                GenreItem::Artist(_) => 3,
                _ => 4,
            }] += 1;
            kinds
        });
        println!(
            "shelf {:?}: tracks/albums/playlists/artists/other {kinds:?}",
            section.title
        );
    }
    let shelves = sections
        .iter()
        .filter(|shelf| !shelf.items.is_empty())
        .count();
    if shelves == 0 {
        bail!("the guest home feed had no non-empty shelves");
    }
    let mut seen = HashSet::new();
    let shelf_tracks = sections
        .iter()
        .flat_map(|shelf| &shelf.items)
        .filter_map(|item| match item {
            GenreItem::Track(track) if playable(track) => track.id.as_ref(),
            _ => None,
        })
        .filter(|id| seen.insert(*id))
        .count();
    let picks = quick_picks.as_deref().unwrap_or_default();
    let real_picks = picks.iter().filter(|track| playable(track)).count();
    let drawn = match real_picks {
        0 => shelf_tracks,
        real => real,
    };

    let tracks = session
        .api
        .search(QUERY)
        .await
        .context("cannot search the guest catalog")?;
    let playable_found = tracks.iter().filter(|track| playable(track)).count();
    println!(
        "guest catalog: {shelves} non-empty shelves, {} listen again, {shelf_tracks} playable shelf tracks, provider quick picks {} ({real_picks} playable), {drawn} quick picks drawn, {} search tracks ({playable_found} playable)",
        listen_again.len(),
        match quick_picks.is_some() {
            true => picks.len().to_string(),
            false => "absent".to_owned(),
        },
        tracks.len(),
    );
    if playable_found == 0 {
        bail!("the guest search found no playable track with a provider id");
    }
    if drawn == 0 {
        bail!("the guest home feed had no playable quick picks and no playable shelf songs");
    }
    Ok(())
}

fn playable(track: &Track) -> bool {
    track.playable && track.provider_id().is_some()
}
