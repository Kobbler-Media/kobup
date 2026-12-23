use std::time::{Duration, Instant};

use dashmap::DashMap;
use url::Url;
use uuid::Uuid;
use webauthn_rs::prelude::*;
use webauthn_rs_proto::ResidentKeyRequirement;

use crate::Config;

const CHALLENGE_TTL: Duration = Duration::from_secs(300);

enum Challenge {
    Register {
        user_id: String,
        state: PasskeyRegistration,
    },
    Login(DiscoverableAuthentication),
}

/// WebAuthn ceremonies. Challenges live in memory: a restart only makes someone tap again.
pub struct Passkeys {
    webauthn: Webauthn,
    challenges: DashMap<String, (Instant, Challenge)>,
}

impl Passkeys {
    /// None when the server is not reached by a domain name, which WebAuthn requires.
    pub fn new(config: &Config) -> Option<Self> {
        let origins: Vec<Url> = config
            .web_origins
            .iter()
            .chain([&config.base_url])
            .filter_map(|o| Url::parse(o).ok())
            .collect();
        let primary = origins.first()?;
        let rp_id = primary.domain()?;
        let mut builder = WebauthnBuilder::new(rp_id, primary)
            .ok()?
            .rp_name("Kobup")
            // The dev server and the API listen on different ports.
            .allow_any_port(rp_id == "localhost");
        for origin in &origins[1..] {
            builder = builder.append_allowed_origin(origin);
        }
        Some(Self {
            webauthn: builder.build().ok()?,
            challenges: DashMap::new(),
        })
    }

    pub fn start_registration(
        &self,
        user_id: &str,
        email: &str,
        existing: &[Passkey],
    ) -> Result<(String, CreationChallengeResponse), WebauthnError> {
        let handle = Uuid::parse_str(user_id).map_err(|_| WebauthnError::InvalidUserUniqueId)?;
        let exclude = existing.iter().map(|k| k.cred_id().clone()).collect();
        let (mut options, state) =
            self.webauthn
                .start_passkey_registration(handle, email, email, Some(exclude))?;
        // Login starts without an account name, so the authenticator has to store the credential.
        if let Some(selection) = options.public_key.authenticator_selection.as_mut() {
            selection.resident_key = Some(ResidentKeyRequirement::Required);
            selection.require_resident_key = true;
        }
        let user_id = user_id.to_string();
        Ok((
            self.remember(Challenge::Register { user_id, state }),
            options,
        ))
    }

    pub fn finish_registration(
        &self,
        challenge_id: &str,
        user_id: &str,
        credential: &RegisterPublicKeyCredential,
    ) -> Result<Passkey, WebauthnError> {
        match self.take(challenge_id) {
            Some(Challenge::Register { user_id: id, state }) if id == user_id => self
                .webauthn
                .finish_passkey_registration(credential, &state),
            _ => Err(WebauthnError::ChallengeNotFound),
        }
    }

    pub fn start_login(&self) -> Result<(String, RequestChallengeResponse), WebauthnError> {
        let (options, state) = self.webauthn.start_discoverable_authentication()?;
        Ok((self.remember(Challenge::Login(state)), options))
    }

    /// The account the credential says it belongs to; proven only by `finish_login`.
    pub fn claimed_user(&self, credential: &PublicKeyCredential) -> Option<String> {
        self.webauthn
            .identify_discoverable_authentication(credential)
            .ok()
            .map(|(user, _)| user.to_string())
    }

    /// Returns the credential used, with its signature counter advanced.
    pub fn finish_login(
        &self,
        challenge_id: &str,
        credential: &PublicKeyCredential,
        passkeys: Vec<Passkey>,
    ) -> Result<Passkey, WebauthnError> {
        let Some(Challenge::Login(state)) = self.take(challenge_id) else {
            return Err(WebauthnError::ChallengeNotFound);
        };
        let mut passkey = passkeys
            .into_iter()
            .find(|key| key.cred_id()[..] == *credential.get_credential_id())
            .ok_or(WebauthnError::CredentialNotFound)?;
        let result = self
            .webauthn
            .finish_discoverable_authentication_v2(credential, state, &passkey)?;
        passkey.update_credential(&result);
        Ok(passkey)
    }

    fn remember(&self, challenge: Challenge) -> String {
        self.challenges
            .retain(|_, (created, _)| created.elapsed() < CHALLENGE_TTL);
        let id = Uuid::new_v4().to_string();
        self.challenges
            .insert(id.clone(), (Instant::now(), challenge));
        id
    }

    /// A challenge answers one attempt, right or wrong.
    fn take(&self, id: &str) -> Option<Challenge> {
        let (_, (created, challenge)) = self.challenges.remove(id)?;
        (created.elapsed() < CHALLENGE_TTL).then_some(challenge)
    }
}
