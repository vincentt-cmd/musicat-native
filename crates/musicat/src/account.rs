//! The account's own sign-in as settings shows it: its email, a new password, and signing out on
//! the project as well as on this computer. These are Supabase Auth's own calls, the ones
//! supabase-js makes, and they change nothing else on the project.

use anyhow::Result;
use async_trait::async_trait;
use music::Declined;
use music::features::AccountSecurity;
use reqwest::StatusCode;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;

use crate::client::{APIKEY, MusicatClient, authenticate, lost};
use crate::invite::PASSWORD_MIN;

#[async_trait]
impl AccountSecurity for MusicatClient {
    fn email(&self) -> String {
        MusicatClient::email(self).to_owned()
    }

    /// Signs in again with `current` first. That proves the password, and the fresh session is
    /// recent enough for a project that lets only a recent sign-in change it.
    async fn change_password(&self, current: &str, new: &str) -> Result<()> {
        if new.chars().count() < PASSWORD_MIN {
            return Err(Declined::ShortPassword {
                least: PASSWORD_MIN,
            }
            .into());
        }
        let fresh = authenticate(self.server(), self.key(), self.email(), current).await?;
        let response = self
            .http()
            .put(format!("{}/auth/v1/user", self.server()))
            .header(APIKEY, self.key())
            .header(AUTHORIZATION, format!("Bearer {}", fresh.access_token))
            .json(&serde_json::json!({ "password": new }))
            .send()
            .await
            .map_err(lost)?;
        let status = response.status();
        log::info!("musicat: the password change answered {status}");
        if status.is_success() {
            self.adopt(fresh).await;
            return Ok(());
        }
        let said = response
            .json::<Refusal>()
            .await
            .ok()
            .and_then(Refusal::words);
        match (status, said) {
            (StatusCode::UNPROCESSABLE_ENTITY | StatusCode::BAD_REQUEST, Some(words)) => {
                Err(Declined::Said(words).into())
            }
            _ => anyhow::bail!("musicat answered the password change with {status}"),
        }
    }

    /// Ends this session alone, so the account stays signed in on its other devices.
    async fn revoke(&self) -> Result<()> {
        let token = self.access_token().await?;
        let response = self
            .http()
            .post(format!("{}/auth/v1/logout?scope=local", self.server()))
            .header(APIKEY, self.key())
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .send()
            .await
            .map_err(lost)?;
        let status = response.status();
        log::info!("musicat: the sign-out answered {status}");
        // a session the project already ended is as good as ended now
        match status.is_success() || status == StatusCode::UNAUTHORIZED {
            true => Ok(()),
            false => anyhow::bail!("musicat answered the sign-out with {status}"),
        }
    }
}

/// What Supabase Auth says when it turns a request down. Newer versions call it `msg`, older
/// ones `error_description`.
#[derive(Deserialize)]
struct Refusal {
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

impl Refusal {
    fn words(self) -> Option<String> {
        self.msg
            .or(self.error_description)
            .map(|words| words.trim().to_owned())
            .filter(|words| !words.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::Refusal;

    #[test]
    fn a_refusal_reads_either_spelling() {
        let newer: Refusal =
            serde_json::from_str(r#"{"code":422,"msg":" Password is too weak "}"#).unwrap();
        let older: Refusal =
            serde_json::from_str(r#"{"error":"x","error_description":"Too weak"}"#).unwrap();
        let empty: Refusal = serde_json::from_str(r#"{"msg":"  "}"#).unwrap();

        assert_eq!(newer.words().as_deref(), Some("Password is too weak"));
        assert_eq!(older.words().as_deref(), Some("Too weak"));
        assert_eq!(empty.words(), None);
    }
}
