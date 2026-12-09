//! Joining Musicat with an invite code, the way Musicat Desktop's sign-in page does it: the
//! project's `media` function checks the code, claims it and makes a listener account with the
//! email, password and name given. The account can sign in at once, with no email to confirm.

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use music::features::Invites;
use music::{Declined, Invite};
use reqwest::StatusCode;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;

use crate::auth;
use crate::client::lost;

/// The shortest password the project takes for a new account.
pub(crate) const PASSWORD_MIN: usize = 8;
/// The longest name the project keeps for a new account.
const NAME_MAX: usize = 40;

/// Makes Musicat accounts from invite codes.
pub(crate) struct MusicatInvites;

#[async_trait]
impl Invites for MusicatInvites {
    async fn redeem(&self, invite: &Invite) -> Result<()> {
        let body = checked(invite)?;
        let (server, key) = auth::project("")?;
        let response = reqwest::Client::new()
            .post(format!("{server}/functions/v1/media"))
            .header("apikey", &key)
            .header(AUTHORIZATION, format!("Bearer {key}"))
            .json(&body)
            .send()
            .await
            .map_err(lost)?;
        let status = response.status();
        log::info!("musicat: the invite answered {status}");
        if status.is_success() {
            return Ok(());
        }
        let said = response
            .json::<Answer>()
            .await
            .ok()
            .and_then(|answer| answer.error)
            .map(|words| words.trim().to_owned())
            .filter(|words| !words.is_empty());
        match (status, said) {
            (StatusCode::BAD_REQUEST, Some(words)) => Err(Declined::Said(words).into()),
            (_, said) => Err(anyhow::anyhow!(said.unwrap_or_default()))
                .with_context(|| format!("musicat answered the invite with {status}")),
        }
    }
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    error: Option<String>,
}

/// The invite as it is sent: every field filled in, the code in capitals and the name cut to
/// what the project keeps. What the project would refuse anyway is refused here, before
/// anything is sent.
fn checked(invite: &Invite) -> Result<serde_json::Value, Declined> {
    let code = invite.code.trim().to_uppercase();
    let name: String = invite.name.trim().chars().take(NAME_MAX).collect();
    let email = invite.email.trim();
    if code.is_empty() || name.is_empty() || email.is_empty() {
        return Err(Declined::Incomplete);
    }
    if invite.password.chars().count() < PASSWORD_MIN {
        return Err(Declined::ShortPassword {
            least: PASSWORD_MIN,
        });
    }
    Ok(serde_json::json!({
        "action": "redeem",
        "code": code,
        "email": email,
        "password": invite.password,
        "name": name,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invite(code: &str, name: &str, email: &str, password: &str) -> Invite {
        Invite {
            code: code.to_owned(),
            name: name.to_owned(),
            email: email.to_owned(),
            password: password.to_owned(),
        }
    }

    #[test]
    fn an_invite_goes_out_trimmed_with_the_code_in_capitals() {
        let body = checked(&invite(
            " abcde-fghjk ",
            "  Sam  ",
            " sam@example.com ",
            "long enough",
        ))
        .unwrap();
        assert_eq!(body["action"], "redeem");
        assert_eq!(body["code"], "ABCDE-FGHJK");
        assert_eq!(body["name"], "Sam");
        assert_eq!(body["email"], "sam@example.com");
        assert_eq!(body["password"], "long enough");
    }

    #[test]
    fn a_name_is_cut_to_the_longest_the_project_keeps() {
        let long = "n".repeat(NAME_MAX + 10);
        let body = checked(&invite("CODE", &long, "a@b.c", "password")).unwrap();
        assert_eq!(body["name"].as_str().unwrap().chars().count(), NAME_MAX);
    }

    #[test]
    fn an_empty_field_or_a_short_password_is_refused_before_sending() {
        let empty = |code, name| checked(&invite(code, name, "a@b.c", "password")).unwrap_err();
        assert_eq!(empty("", "Sam"), Declined::Incomplete);
        assert_eq!(empty("CODE", " "), Declined::Incomplete);
        let short = checked(&invite("CODE", "Sam", "a@b.c", "short")).unwrap_err();
        assert_eq!(short, Declined::ShortPassword { least: 8 });
    }
}
