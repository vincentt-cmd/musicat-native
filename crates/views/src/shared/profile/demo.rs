//! The made-up listener the profile shows for the social features Musicat has no backend for
//! yet: a visitor's view of someone else's profile, their friends and the friend request
//! between you. None of it comes from an account, and nothing done to it leaves the dialog.
//! The names and songs are invented and only ever drawn under the demo banner.

use logic::profile::{CardKind, Layout, Visibility};

/// Where the friend request between you and the demo listener stands, which the demo buttons
/// move through without sending anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Friendship {
    #[default]
    None,
    Sent,
    Received,
    Friends,
}

impl Friendship {
    pub(super) const ALL: [Friendship; 4] = [
        Friendship::None,
        Friendship::Sent,
        Friendship::Received,
        Friendship::Friends,
    ];

    /// The Fluent key naming the state in the demo's state picker.
    pub(super) fn key(self) -> &'static str {
        match self {
            Friendship::None => "profile-demo-state-none",
            Friendship::Sent => "profile-demo-state-sent",
            Friendship::Received => "profile-demo-state-received",
            Friendship::Friends => "profile-demo-state-friends",
        }
    }
}

/// One invented song of the demo profile.
pub(super) struct Song {
    pub(super) title: &'static str,
    pub(super) artist: &'static str,
    pub(super) plays: usize,
}

/// The demo listener's name, handle and bio.
pub(super) const NAME: &str = "Mara Lindqvist";
pub(super) const HANDLE: &str = "maral";
pub(super) const BIO: &str = "Late-night synth records, field recordings and anything with a \
    brass section. Ask me about the tape I found in a Gothenburg flea market.";
/// How many friends the demo listener has, and the first few of them.
pub(super) const FRIEND_COUNT: usize = 12;
pub(super) const FRIENDS: [&str; 4] = ["Iko Tanaka", "Ren Okafor", "Juno Vale", "Pia Marsh"];
/// What the demo listener plays now.
pub(super) const NOW_PLAYING: Song = Song {
    title: "Harbour Lights (Night Version)",
    artist: "The Low Tides",
    plays: 0,
};
pub(super) const TOP_TRACKS: [Song; 4] = [
    Song {
        title: "Harbour Lights",
        artist: "The Low Tides",
        plays: 41,
    },
    Song {
        title: "Paper Moons",
        artist: "Odile Park",
        plays: 33,
    },
    Song {
        title: "Kettle Song",
        artist: "Brass Animal",
        plays: 27,
    },
    Song {
        title: "Saltwater Static",
        artist: "Vera Holm",
        plays: 19,
    },
];
pub(super) const TOP_ARTISTS: [Song; 4] = [
    Song {
        title: "The Low Tides",
        artist: "",
        plays: 88,
    },
    Song {
        title: "Odile Park",
        artist: "",
        plays: 54,
    },
    Song {
        title: "Brass Animal",
        artist: "",
        plays: 40,
    },
    Song {
        title: "Vera Holm",
        artist: "",
        plays: 23,
    },
];
pub(super) const RECENT: [Song; 4] = [
    Song {
        title: "Fog Index",
        artist: "Odile Park",
        plays: 0,
    },
    Song {
        title: "Harbour Lights",
        artist: "The Low Tides",
        plays: 0,
    },
    Song {
        title: "Tin Roof",
        artist: "Brass Animal",
        plays: 0,
    },
    Song {
        title: "North Window",
        artist: "Vera Holm",
        plays: 0,
    },
];
pub(super) const PLAYLISTS: [Song; 2] = [
    Song {
        title: "Night bus home",
        artist: "",
        plays: 24,
    },
    Song {
        title: "Flea market finds",
        artist: "",
        plays: 61,
    },
];
pub(super) const ALBUMS: [Song; 3] = [
    Song {
        title: "Lantern Season",
        artist: "The Low Tides",
        plays: 0,
    },
    Song {
        title: "Small Hours",
        artist: "Odile Park",
        plays: 0,
    },
    Song {
        title: "Brass Animal",
        artist: "Brass Animal",
        plays: 0,
    },
];

/// The demo listener's cards: every card shown in the usual order, with what they played last
/// kept for friends, so the visitor's view shows what a friends-only card looks like before and
/// after a request.
pub(super) fn layout() -> Layout {
    Layout::all_shown()
}

/// Who each of the demo listener's cards is meant for.
pub(super) fn visibility(kind: CardKind) -> Visibility {
    match kind {
        CardKind::Recent | CardKind::NowPlaying => Visibility::Friends,
        _ => Visibility::Everyone,
    }
}
