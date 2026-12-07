use std::path::PathBuf;

use anyhow::{Context as _, Result};
use music::credentials;
use serde::{Deserialize, Serialize};

/// The environment variables that name the Musicat project, the same two values Musicat Desktop
/// reads from its own env file. The key is the publishable one, never a secret key.
const URL_VAR: &str = "MUSICAT_SUPABASE_URL";
const KEY_VAR: &str = "MUSICAT_SUPABASE_KEY";

/// A Musicat sign-in as it is kept on disk. The password is never kept: Supabase Auth hands out
/// an access token and a refresh token for it, and the refresh token buys the next pair.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Credentials {
    /// The project address with no trailing slash.
    pub server: String,
    /// The project's publishable key, which every request names itself with.
    pub key: String,
    pub user_id: String,
    pub email: String,
    /// The display name of the account's profile, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub access_token: String,
    pub refresh_token: String,
    /// When the access token stops working, in Unix seconds.
    pub expires_at: i64,
}

impl Credentials {
    /// What the account is called where a name is shown: the profile's name, or the part of the
    /// email before the at sign.
    pub fn label(&self) -> String {
        let named = self.name.as_deref().map(str::trim).unwrap_or_default();
        match named.is_empty() {
            false => named.to_owned(),
            true => self
                .email
                .split('@')
                .next()
                .unwrap_or(&self.email)
                .to_owned(),
        }
    }
}

/// The project a build was made for, when the same two variables were set while it compiled. A
/// release build carries them, so a person signing in only types an email and a password.
const BUILT_URL: Option<&str> = option_env!("MUSICAT_SUPABASE_URL");
const BUILT_KEY: Option<&str> = option_env!("MUSICAT_SUPABASE_KEY");

/// One of the project's two values: the environment's when it sets one, which lets a run point
/// at another project such as the local stack, and otherwise the one the build carries.
fn configured(var: &str, built: Option<&str>) -> Option<String> {
    std::env::var(var)
        .ok()
        .or_else(|| built.map(str::to_owned))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The project a new sign-in goes to. `typed` is the server field of the sign-in dialog: an
/// address typed there wins, and anything else, such as the word `musicat`, means the project
/// the app is configured with. The key always comes from that configuration.
pub fn project(typed: &str) -> Result<(String, String)> {
    let typed = typed.trim().trim_end_matches('/');
    let server = match typed.contains("://") {
        true => typed.to_owned(),
        false => configured(URL_VAR, BUILT_URL)
            .with_context(|| format!("{URL_VAR} is not set, so the musicat project is unknown"))?
            .trim_end_matches('/')
            .to_owned(),
    };
    let key = configured(KEY_VAR, BUILT_KEY)
        .with_context(|| format!("{KEY_VAR} is not set, so the musicat project has no key"))?;
    if !server.starts_with("https://") && !server.starts_with("http://127.0.0.1") {
        anyhow::bail!("the musicat project address must be https");
    }
    if key.is_empty() || key.starts_with("sb_secret_") {
        anyhow::bail!("the musicat key must be the project's publishable key");
    }
    Ok((server, key))
}

/// Where the account with slug `slug` keeps its sign-in.
fn path(slug: &str) -> PathBuf {
    credentials::dir(slug).join(credentials::FILE)
}

/// The sign-in kept for the account `slug`, or `None` when there is none or it is missing a part.
pub fn load(slug: &str) -> Option<Credentials> {
    let bytes = std::fs::read(path(slug)).ok()?;
    let credentials: Credentials = serde_json::from_slice(&bytes).ok()?;
    let whole = !credentials.server.is_empty()
        && !credentials.key.is_empty()
        && !credentials.user_id.is_empty()
        && !credentials.refresh_token.is_empty();
    whole.then_some(credentials)
}

pub fn store(slug: &str, stored: &Credentials) -> Result<()> {
    let bytes =
        serde_json::to_vec_pretty(stored).context("cannot serialize musicat credentials")?;
    credentials::write(&path(slug), &bytes).context("cannot store musicat credentials")
}

pub fn forget(slug: &str) {
    credentials::remove(&path(slug));
}
