//! What a listener's profile holds and how its cards are arranged: the cards in two columns and a
//! hidden shelf, the time range of a top list, who a card is meant for, a draft of the identity,
//! and the top tracks and artists counted from the plays a device kept. Nothing here knows where
//! a profile is stored, so a desktop prototype and a future account-backed profile share it.

use std::collections::HashMap;
use std::sync::Arc;

use music::Track;

/// The longest display name a profile takes.
pub const NAME_MAX: usize = 64;
/// The longest bio a profile takes.
pub const BIO_MAX: usize = 300;
/// The shortest and longest handle a profile takes.
pub const HANDLE_LEN: std::ops::RangeInclusive<usize> = 3..=30;

const DAY: i64 = 24 * 60 * 60;

/// One card a profile can show. A profile holds each kind once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardKind {
    NowPlaying,
    TopTracks,
    TopArtists,
    Recent,
    PinnedPlaylists,
    SavedAlbums,
}

impl CardKind {
    pub const ALL: [CardKind; 6] = [
        CardKind::NowPlaying,
        CardKind::TopTracks,
        CardKind::TopArtists,
        CardKind::Recent,
        CardKind::PinnedPlaylists,
        CardKind::SavedAlbums,
    ];

    /// Whether the card lists the most played over a time range the owner picks.
    pub fn ranged(self) -> bool {
        matches!(self, CardKind::TopTracks | CardKind::TopArtists)
    }
}

/// The span of plays a top list counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    Week,
    #[default]
    Month,
    All,
}

impl Range {
    pub const ALL: [Range; 3] = [Range::Week, Range::Month, Range::All];

    /// The earliest play, in Unix seconds, the range counts at `now`, or `None` for every play.
    pub fn since(self, now: i64) -> Option<i64> {
        match self {
            Range::Week => Some(now - 7 * DAY),
            Range::Month => Some(now - 30 * DAY),
            Range::All => None,
        }
    }
}

/// Who a card is meant for once profiles can be seen by others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Everyone,
    Friends,
}

/// A step the owner moves a card by, from its menu: the keyboard's way to do what a drag does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Across,
}

/// Where the cards sit: two columns shown top to bottom, and the hidden shelf only the owner
/// sees. Every kind is in exactly one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub columns: [Vec<CardKind>; 2],
    pub hidden: Vec<CardKind>,
}

impl Default for Layout {
    /// What is playing and the top tracks lead the left column, what was played last and the
    /// top artists the right, and the playlists and albums follow.
    fn default() -> Self {
        Self {
            columns: [
                vec![
                    CardKind::NowPlaying,
                    CardKind::TopTracks,
                    CardKind::PinnedPlaylists,
                ],
                vec![
                    CardKind::Recent,
                    CardKind::TopArtists,
                    CardKind::SavedAlbums,
                ],
            ],
            hidden: Vec::new(),
        }
    }
}

impl Layout {
    /// The column and row of a shown card, or `None` for a hidden one.
    pub fn place(&self, kind: CardKind) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().find_map(|(column, cards)| {
            cards
                .iter()
                .position(|card| *card == kind)
                .map(|row| (column, row))
        })
    }

    pub fn is_hidden(&self, kind: CardKind) -> bool {
        self.hidden.contains(&kind)
    }

    /// Whether `step` would move `kind` anywhere, so a menu can leave out a step that would not.
    pub fn can_move(&self, kind: CardKind, step: Move) -> bool {
        let Some((column, row)) = self.place(kind) else {
            return false;
        };
        match step {
            Move::Up => row > 0,
            Move::Down => row + 1 < self.columns[column].len(),
            Move::Across => true,
        }
    }

    /// Moves a shown card one row up or down its column, or to the end of the other column.
    pub fn moved(&self, kind: CardKind, step: Move) -> Self {
        let mut next = self.clone();
        let Some((column, row)) = self.place(kind) else {
            return next;
        };
        match step {
            Move::Up if row > 0 => next.columns[column].swap(row, row - 1),
            Move::Down if row + 1 < self.columns[column].len() => {
                next.columns[column].swap(row, row + 1)
            }
            Move::Across => {
                next.columns[column].remove(row);
                next.columns[1 - column].push(kind);
            }
            _ => {}
        }
        next
    }

    /// Puts a shown card on the hidden shelf.
    pub fn hide(&self, kind: CardKind) -> Self {
        let mut next = self.clone();
        let Some((column, row)) = self.place(kind) else {
            return next;
        };
        next.columns[column].remove(row);
        next.hidden.push(kind);
        next
    }

    /// Brings a hidden card back, at the end of the shorter column.
    pub fn show(&self, kind: CardKind) -> Self {
        let mut next = self.clone();
        let Some(at) = self.hidden.iter().position(|card| *card == kind) else {
            return next;
        };
        next.hidden.remove(at);
        let shorter = match next.columns[0].len() <= next.columns[1].len() {
            true => 0,
            false => 1,
        };
        next.columns[shorter].push(kind);
        next
    }

    /// The shown cards in one column for a narrow profile, read across the rows of the two.
    pub fn single(&self) -> Vec<CardKind> {
        let rows = self.columns[0].len().max(self.columns[1].len());
        (0..rows)
            .flat_map(|row| {
                self.columns
                    .iter()
                    .filter_map(move |column| column.get(row).copied())
            })
            .collect()
    }
}

/// What the profile editor changes: the name, the handle without its `@`, the bio, and the
/// picture as an address or a file on this computer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub handle: String,
    pub bio: String,
    pub picture: Option<String>,
}

/// What is wrong with a draft, each a reason Save stays off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftError {
    NameEmpty,
    NameLong,
    HandleInvalid,
    BioLong,
}

impl Draft {
    /// The draft as it will be kept: trimmed, with the handle in lower case.
    pub fn tidied(&self) -> Self {
        Self {
            name: self.name.trim().to_owned(),
            handle: self.handle.trim().trim_start_matches('@').to_lowercase(),
            bio: self.bio.trim().to_owned(),
            picture: self.picture.clone(),
        }
    }

    /// Every rule the draft breaks. A handle may be left empty; one that is given takes 3 to 30
    /// lower-case letters, digits and underscores.
    pub fn errors(&self) -> Vec<DraftError> {
        let draft = self.tidied();
        let mut errors = Vec::new();
        match draft.name.chars().count() {
            0 => errors.push(DraftError::NameEmpty),
            length if length > NAME_MAX => errors.push(DraftError::NameLong),
            _ => {}
        }
        let handle_ok = draft.handle.is_empty()
            || (HANDLE_LEN.contains(&draft.handle.len())
                && draft
                    .handle
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
        if !handle_ok {
            errors.push(DraftError::HandleInvalid);
        }
        if draft.bio.chars().count() > BIO_MAX {
            errors.push(DraftError::BioLong);
        }
        errors
    }
}

/// One artist of a top list: the name, how often they were played and a cover to show for them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopArtist {
    pub name: Arc<str>,
    pub plays: usize,
    pub cover: Option<Arc<str>>,
}

/// The most played tracks among `plays` since `since`, most played first and the latest played
/// first among equals, with how often each was played. `plays` is newest first, as a history.
pub fn top_tracks(plays: &[Track], since: Option<i64>, limit: usize) -> Vec<(Track, usize)> {
    let mut counted: Vec<(Track, usize)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for track in counted_plays(plays, since) {
        let key = match &track.id {
            Some(id) => id.to_string(),
            None => format!("{}\u{1f}{}", track.name, track.artists),
        };
        match at.get(&key) {
            Some(index) => counted[*index].1 += 1,
            None => {
                at.insert(key, counted.len());
                counted.push((track.clone(), 1));
            }
        }
    }
    // a stable sort keeps the newest first among tracks played as often
    counted.sort_by_key(|(_, plays)| std::cmp::Reverse(*plays));
    counted.truncate(limit);
    counted
}

/// The most played artists among `plays` since `since`, counted by the artist line of each
/// play, with the cover of their latest play.
pub fn top_artists(plays: &[Track], since: Option<i64>, limit: usize) -> Vec<TopArtist> {
    let mut counted: Vec<TopArtist> = Vec::new();
    let mut at: HashMap<Arc<str>, usize> = HashMap::new();
    for track in counted_plays(plays, since) {
        let name = match track.artist_refs.first() {
            Some(artist) => Arc::from(artist.name.as_str()),
            None => track.artists.clone(),
        };
        if name.trim().is_empty() {
            continue;
        }
        match at.get(&name) {
            Some(index) => counted[*index].plays += 1,
            None => {
                at.insert(name.clone(), counted.len());
                counted.push(TopArtist {
                    name,
                    plays: 1,
                    cover: track.cover.clone(),
                });
            }
        }
    }
    counted.sort_by_key(|artist| std::cmp::Reverse(artist.plays));
    counted.truncate(limit);
    counted
}

/// The plays a top list counts: those played at or after `since`, every one when it is `None`.
fn counted_plays(plays: &[Track], since: Option<i64>) -> impl Iterator<Item = &Track> {
    plays.iter().filter(move |track| match since {
        Some(since) => track.added_at.is_some_and(|played| played >= since),
        None => true,
    })
}
