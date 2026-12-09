//! Runs Musicat's likes and playlists end to end without a window, through the same traits the
//! app uses, and puts back everything it changed: it likes and unlikes one track, and makes,
//! fills, reorders, renames and deletes one playlist of its own.
//!
//! ```sh
//! cargo run --package musicat --example keep
//! ```
//!
//! It writes to the project it is pointed at, so point it at a local stack.
//! `MUSICAT_SUPABASE_URL` and `MUSICAT_SUPABASE_KEY` name the project. With no kept sign-in it
//! signs in with `MUSICAT_EMAIL` and `MUSICAT_PASSWORD`.

use std::sync::Arc;

use anyhow::{Context as _, Result, ensure};
use music::features::PlaylistOrder;
use music::{MusicProvider as _, SignIn, Track};

/// The name of the playlist the run makes and deletes.
const NAME: &str = "Prototype check";

fn ids(tracks: &[Track]) -> Vec<String> {
    tracks
        .iter()
        .filter_map(|track| track.provider_id().map(str::to_owned))
        .collect()
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();
    let server = std::env::var("MUSICAT_SUPABASE_URL").unwrap_or_default();
    ensure!(
        server.starts_with("http://127.0.0.1"),
        "this run writes likes and playlists, so it only runs against a local stack"
    );

    let provider = musicat::MusicatProvider::new();
    let session = match provider.restore().await? {
        Some(session) => session,
        None => {
            let method = SignIn::Credentials {
                server: String::new(),
                username: std::env::var("MUSICAT_EMAIL").context("MUSICAT_EMAIL is not set")?,
                password: std::env::var("MUSICAT_PASSWORD")
                    .context("MUSICAT_PASSWORD is not set")?,
            };
            let (_sender, input) = tokio::sync::mpsc::unbounded_channel();
            provider.sign_in(method, Arc::new(|_| {}), input).await?
        }
    };
    let api = &session.api;
    println!("account: {}", session.profile.display_name);
    let library = ids(&api.all_tracks().await?);
    ensure!(library.len() >= 3, "the library needs three tracks");
    let (first, second, third) = (&library[0], &library[1], &library[2]);

    // likes
    let before = ids(&api.saved_tracks().await?);
    let was_liked = before.contains(first);
    api.set_track_saved(first, true).await?;
    api.set_track_saved(first, true).await?;
    let liked = api.saved_tracks().await?;
    ensure!(ids(&liked).contains(first), "the like was not kept");
    ensure!(
        ids(&liked).iter().filter(|id| *id == first).count() == 1,
        "liking twice kept two likes"
    );
    let dated = liked.iter().find(|track| track.has_id(first));
    ensure!(
        dated.is_some_and(|track| track.added_at.is_some()),
        "the like has no date"
    );
    println!("likes: liked {first}, {} liked in all", liked.len());
    api.set_track_saved(first, false).await?;
    ensure!(
        !ids(&api.saved_tracks().await?).contains(first),
        "the like was not removed"
    );
    println!("likes: unliked it again");
    let refused = api
        .set_track_saved("00000000-0000-4000-8000-000000000000", true)
        .await;
    ensure!(refused.is_err(), "a track outside the library was liked");
    println!("likes: a track outside the library is refused");
    if was_liked {
        api.set_track_saved(first, true).await?;
    }

    // playlists
    let listed_before = api.playlists().await?.len();
    let id = api.create_playlist(NAME).await?;
    println!("playlists: made {id}");
    for track in [first, second, third, second] {
        api.add_track_to_playlist(&id, track).await?;
    }
    let detail = api.playlist(&id).await?;
    let held = ids(&detail.tracks);
    ensure!(
        held == [first.clone(), second.clone(), third.clone()],
        "the playlist holds {held:?}"
    );
    ensure!(
        detail.playlist.owned && !detail.playlist.public,
        "a new playlist is the account's own and private"
    );
    println!("playlists: three tracks in the order added, the repeat left out");

    let order = session
        .features
        .get::<dyn PlaylistOrder>()
        .context("the session cannot reorder playlists")?;
    let wanted = vec![third.clone(), first.clone(), second.clone()];
    order.reorder_playlist(&id, &held, &wanted).await?;
    ensure!(
        ids(&api.playlist_tracks(&id).await?) == wanted,
        "the new order was not kept"
    );
    let stale = order.reorder_playlist(&id, &held, &wanted).await;
    ensure!(
        stale.is_err(),
        "an order made from a stale listing was kept"
    );
    println!("playlists: reordered, and a stale order is refused");

    api.remove_track_from_playlist(&id, first).await?;
    ensure!(
        ids(&api.playlist_tracks(&id).await?) == [third.clone(), second.clone()],
        "the track was not removed"
    );
    api.rename_playlist(&id, "Prototype check, renamed").await?;
    let listed = api.playlists().await?;
    let row = listed
        .iter()
        .find(|playlist| playlist.id.as_str() == id)
        .context("the playlist is not listed")?;
    ensure!(
        row.name == "Prototype check, renamed" && row.track_count == 2,
        "the list shows {} with {} tracks",
        row.name,
        row.track_count
    );
    println!("playlists: removed one track and renamed, the list shows 2 tracks");

    api.delete_playlist(&id).await?;
    ensure!(
        api.playlists().await?.len() == listed_before,
        "the playlist was not deleted"
    );
    ensure!(
        api.playlist(&id).await.is_err(),
        "the deleted playlist still opens"
    );
    println!("playlists: deleted, nothing left behind");
    Ok(())
}
