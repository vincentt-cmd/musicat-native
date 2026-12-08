//! Musicat's Home, the way Musicat Desktop's is: what the account played lately, the songs added
//! last and albums from the library, newest first. All of it comes from the account's own rows,
//! which hold only what it may see, so nothing is asked of Liner. Quick picks stay the app's own
//! mix from the library.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use music::{Album, GenreItem, GenreSection, HomeFeed};
use serde::Deserialize;

use crate::client::{MusicatClient, Row};

/// How many items one shelf shows, as many as Musicat Desktop's.
const SHELF: usize = 12;
/// How many of the newest plays Recently played reads, as Musicat Desktop does.
const PLAYS: usize = 200;

#[derive(Deserialize)]
struct Play {
    #[serde(default)]
    track_id: Option<String>,
}

impl MusicatClient {
    pub(crate) async fn home_feed(&self) -> Result<HomeFeed> {
        let rows = self.listing().await?;
        // the plays are one shelf, so plays that cannot be read leave the others standing
        let played = self.plays().await.unwrap_or_else(|error| {
            log::warn!("musicat: cannot read the recent plays: {error:#}");
            Vec::new()
        });
        let tracks = |picked: Vec<&Row>| -> Vec<GenreItem> {
            picked
                .into_iter()
                .map(|row| GenreItem::Track(self.track_of(row)))
                .collect()
        };
        let albums: Vec<GenreItem> = newest(self.albums_of(&rows))
            .into_iter()
            .map(GenreItem::Album)
            .collect();
        let sections = [
            (
                "home-recently-played",
                tracks(recently_played(&played, &rows)),
            ),
            ("home-recently-added", tracks(recently_added(&rows))),
            ("home-from-library", albums),
        ]
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .map(|(title, items)| GenreSection {
            title: title.to_owned(),
            items,
            more: None,
        })
        .collect();
        Ok(HomeFeed {
            sections,
            ..HomeFeed::default()
        })
    }

    /// The tracks of the account's newest plays, newest first. A play stays the account's own:
    /// the project lets it read only its rows, and the query asks for them by name as well.
    async fn plays(&self) -> Result<Vec<String>> {
        let plays: Vec<Play> = self
            .rows(
                "plays",
                &[
                    ("select", "track_id".to_owned()),
                    ("user_id", format!("eq.{}", self.user_id())),
                    ("order", "played_at.desc".to_owned()),
                    ("limit", PLAYS.to_string()),
                ],
            )
            .await?;
        Ok(plays.into_iter().filter_map(|play| play.track_id).collect())
    }
}

/// The songs of `played`, each once at its newest play, that the account may still see.
fn recently_played<'a>(played: &[String], rows: &'a [Row]) -> Vec<&'a Row> {
    let by_id: HashMap<&str, &Row> = rows.iter().map(|row| (row.id.as_str(), row)).collect();
    let mut seen = HashSet::new();
    played
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .filter_map(|id| by_id.get(id.as_str()).copied())
        .take(SHELF)
        .collect()
}

/// The songs uploaded last, newest first. Supabase writes every `created_at` in one form, so
/// the text sorts as the time does.
fn recently_added(rows: &[Row]) -> Vec<&Row> {
    let mut dated: Vec<&Row> = rows.iter().filter(|row| row.created_at.is_some()).collect();
    dated.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    dated.truncate(SHELF);
    dated
}

/// The albums of the newest years first, as Musicat Desktop lists From the library.
fn newest(mut albums: Vec<Album>) -> Vec<Album> {
    albums.sort_by_key(|album| std::cmp::Reverse(album.year));
    albums.truncate(SHELF);
    albums
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, added: Option<&str>) -> Row {
        serde_json::from_value(serde_json::json!({ "id": id, "created_at": added }))
            .expect("a row with an id and an upload time")
    }

    #[test]
    fn recently_played_keeps_each_song_once_and_leaves_out_what_the_account_cannot_see() {
        let rows = [row("a", None), row("b", None)];
        let played = ["b", "gone", "a", "b"].map(str::to_owned);

        let ids: Vec<&str> = recently_played(&played, &rows)
            .iter()
            .map(|row| row.id.as_str())
            .collect();

        assert_eq!(ids, ["b", "a"]);
    }

    #[test]
    fn recently_added_puts_the_newest_upload_first() {
        let rows = [
            row("old", Some("2026-01-01T00:00:00+00:00")),
            row("undated", None),
            row("new", Some("2026-12-05T10:00:00+00:00")),
        ];

        let ids: Vec<&str> = recently_added(&rows)
            .iter()
            .map(|row| row.id.as_str())
            .collect();

        assert_eq!(ids, ["new", "old"]);
    }

    #[test]
    fn the_library_shelf_leads_with_the_newest_year() {
        let album = |name: &str, year| Album {
            name: name.to_owned(),
            year,
            ..Album::default()
        };

        let names: Vec<String> = newest(vec![album("a", 1999), album("b", 2024), album("c", 0)])
            .into_iter()
            .map(|album| album.name)
            .collect();

        assert_eq!(names, ["b", "a", "c"]);
    }
}
