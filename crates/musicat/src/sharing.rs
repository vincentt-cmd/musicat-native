//! The owner sharing their private songs with listeners, the way Musicat Desktop's "share all"
//! does: `tracks.shared` turned on. Row-level security lets only the owner change `tracks` and
//! lets every signed-in listener read a shared one, and nothing here reaches anyone signed out.
//! The change is one `PATCH` over the private rows, filtered on the server, so it never lists
//! their ids and never stops at the size of a page.

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use jiff::Timestamp;
use music::features::{LibrarySharing, PrivateSongs};
use reqwest::Method;
use reqwest::header::CONTENT_RANGE;
use serde::Deserialize;
use serde_json::json;

use crate::MusicatClient;

/// When a private song reached the library, all a count reads of the newest one.
#[derive(Deserialize)]
struct Arrived {
    created_at: String,
}

#[async_trait]
impl LibrarySharing for MusicatClient {
    async fn private_songs(&self) -> Result<PrivateSongs> {
        let response = self
            .send(
                Method::GET,
                "tracks",
                &[
                    ("select", "created_at".to_owned()),
                    ("shared", "is.false".to_owned()),
                    ("order", "created_at.desc".to_owned()),
                    ("limit", "1".to_owned()),
                ],
                None,
                Some("count=exact"),
            )
            .await
            .context("cannot count the private musicat songs")?;
        let count = counted(response.headers().get(CONTENT_RANGE))
            .context("musicat did not say how many songs are private")?;
        let newest: Vec<Arrived> = response
            .json()
            .await
            .context("cannot read the newest private musicat song")?;
        let newest = newest
            .first()
            .map(|row| row.created_at.parse::<Timestamp>())
            .transpose()
            .context("musicat answered an upload time that is not one")?;
        // a count of some with no newest song to bound the share by is no count at all
        if count > 0 && newest.is_none() {
            anyhow::bail!("musicat counted {count} private songs but answered none of them");
        }
        Ok(PrivateSongs { count, newest })
    }

    async fn share_private_songs(&self, through: Timestamp) -> Result<u64> {
        let response = self
            .send(
                Method::PATCH,
                "tracks",
                &[
                    ("shared", "is.false".to_owned()),
                    ("created_at", up_to(through)),
                ],
                Some(json!({ "shared": true })),
                Some("return=minimal,count=exact"),
            )
            .await
            .context("cannot share the private musicat songs")?;
        let shared = counted(response.headers().get(CONTENT_RANGE))
            .context("musicat did not say how many songs it shared")?;
        // the listing read before holds no `shared` column, but a listener's view of the library
        // is what changed, and the next read should not wait out the listing's age
        self.forget_listing();
        log::info!("musicat: shared {shared} private songs with listeners");
        Ok(shared)
    }
}

/// The filter that keeps a share to songs uploaded by `through`. The time is written to the
/// microsecond the project keeps, so the newest song counted is not left out.
fn up_to(through: Timestamp) -> String {
    format!("lte.{through}")
}

/// The total PostgREST counted, from a `Content-Range` such as `0-0/9000` or `*/0`. `None` when
/// the header is missing or says the total is unknown, which a caller must never read as zero.
fn counted(range: Option<&reqwest::header::HeaderValue>) -> Option<u64> {
    let (_, total) = range?.to_str().ok()?.rsplit_once('/')?;
    total.parse().ok()
}

#[cfg(test)]
mod tests {
    use reqwest::header::HeaderValue;

    use jiff::Timestamp;

    use super::{counted, up_to};

    /// The count is the total after the slash, whatever range of rows came back, and a header
    /// that does not give one is not a count of zero.
    #[test]
    fn a_count_comes_only_from_a_known_total() {
        let read = |text: &str| counted(Some(&HeaderValue::from_str(text).unwrap()));
        assert_eq!(read("0-0/9000"), Some(9000));
        assert_eq!(read("*/0"), Some(0));
        assert_eq!(read("*/12"), Some(12));
        assert_eq!(read("0-0/*"), None);
        assert_eq!(read("rows"), None);
        assert_eq!(counted(None), None);
    }

    /// The newest upload time the project answers comes back in the share's filter to the
    /// microsecond, so the song it belongs to is shared with the rest.
    #[test]
    fn a_share_reaches_the_newest_song_counted() {
        let newest: Timestamp = "2026-01-01T02:30:00.123456+00:00".parse().unwrap();
        assert_eq!(up_to(newest), "lte.2026-01-01T02:30:00.123456Z");
    }
}
