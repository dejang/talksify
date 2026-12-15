use super::{
    Access, Account, Accounts, OAuthConfig,
    keychain::Keychain,
    oauth::{AuthError, RefreshError, token::Registration},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Session {
    pub(super) host_id: String,
    pub(super) accounts: Vec<Registration>,
    active: Option<String>,
    welcomed: bool,
}

impl Session {
    pub(super) fn status(
        self,
        config: &OAuthConfig,
        welcome: bool,
        warning: Option<String>,
    ) -> Accounts {
        let accounts = self
            .accounts
            .into_iter()
            .map(|account| Account {
                id: account.client_id,
                email: account.email,
                signed_in: account.tokens.is_some(),
                plan_enabled: account.tokens.as_ref().is_some_and(|t| config.enabled(t)),
            })
            .collect();
        Accounts {
            accounts,
            active: self.active,
            welcome,
            warning,
        }
    }

    pub(super) fn account_index(&self, id: &str) -> Result<usize, String> {
        self.accounts
            .iter()
            .position(|r| r.client_id == id)
            .ok_or_else(|| "This account is no longer available.".into())
    }

    pub(super) fn connect(
        &mut self,
        config: &OAuthConfig,
        selected: Option<usize>,
        account: Registration,
    ) -> Result<bool, String> {
        let welcome = !self.welcomed && account.tokens.as_ref().is_some_and(|t| config.enabled(t));
        if let Some(index) = selected {
            let saved = &mut self.accounts[index];
            if saved.client_id != account.client_id || saved.subject != account.subject {
                return Err("The sign-in did not match the selected account.".into());
            }
            self.active = Some(account.client_id.clone());
            *saved = account;
        } else {
            if self
                .accounts
                .iter()
                .any(|r| r.client_id == account.client_id)
            {
                return Err("This registration already exists. Choose the saved account.".into());
            }
            self.active = Some(account.client_id.clone());
            self.accounts.push(account);
        }
        self.welcomed |= welcome;
        Ok(welcome)
    }

    pub(super) async fn resume(
        mut self,
        config: &OAuthConfig,
        store: &Keychain,
        id: Option<String>,
    ) -> Result<Accounts, String> {
        let Some(id) = id.as_deref().or(self.active.as_deref()) else {
            return Ok(self.status(config, false, None));
        };
        let index = self.account_index(id)?;
        let warning = self.activate(config, store, index).await?;
        Ok(self.status(config, false, warning))
    }

    pub(super) async fn authorize(
        mut self,
        config: &OAuthConfig,
        store: &Keychain,
        bound: Option<&str>,
    ) -> Result<Access, String> {
        let id = self
            .active
            .as_deref()
            .ok_or_else(|| format!("Sign in to {} in Settings.", config.name))?;
        if bound.is_some_and(|expected| id != expected) {
            return Err("Close Chat before using a different account.".into());
        }
        let index = self.account_index(id)?;
        if let Some(warning) = self.activate(config, store, index).await? {
            return Err(warning);
        }
        let account = self.accounts.swap_remove(index);
        let tokens = account
            .tokens
            .filter(|t| config.enabled(t))
            .ok_or_else(|| format!("Enable {} access in Settings.", config.name))?;
        Ok(Access {
            account_id: account.client_id,
            email: account.email,
            token: tokens.access_token.into(),
        })
    }

    async fn activate(
        &mut self,
        config: &OAuthConfig,
        store: &Keychain,
        index: usize,
    ) -> Result<Option<String>, String> {
        let switching = self.active.as_ref() != Some(&self.accounts[index].client_id);
        let account = &mut self.accounts[index];
        let tokens = account
            .tokens
            .as_ref()
            .ok_or("Sign in to this account first.")?;
        let now = Utc::now().timestamp();
        let renew = tokens.expires_at <= now + 60 && tokens.refresh_token.is_some();
        if renew || tokens.expires_at <= now {
            let result = if renew {
                config.provider()?.refresh(account).await
            } else {
                Err(RefreshError::Expired)
            };
            match result {
                Ok(tokens) => account.tokens = Some(tokens),
                Err(RefreshError::Temporary(message)) => {
                    return Ok(Some(message));
                }
                Err(RefreshError::Expired) => {
                    self.clear_tokens(store, index).await?;
                    return Ok(Some(format!(
                        "Your {} session expired. Sign in again.",
                        config.name
                    )));
                }
            }
        }
        if switching {
            self.active = Some(account.client_id.clone());
        }
        if switching || renew {
            store.save(self).await?;
        }
        Ok(None)
    }

    async fn clear_tokens(&mut self, store: &Keychain, index: usize) -> Result<(), String> {
        let account = &mut self.accounts[index];
        account.tokens = None;
        if self.active.as_ref() == Some(&account.client_id) {
            self.active = None;
        }
        store.save(self).await
    }

    pub(super) async fn invalidate(
        &mut self,
        store: &Keychain,
        id: &str,
        token: &str,
    ) -> Result<(), String> {
        let index = self.account_index(id)?;
        if self.accounts[index]
            .tokens
            .as_ref()
            .is_some_and(|saved| saved.access_token == token)
        {
            self.clear_tokens(store, index).await?;
        }
        Ok(())
    }

    pub(super) async fn sign_out(
        mut self,
        config: &OAuthConfig,
        store: &Keychain,
        id: &str,
    ) -> Result<Accounts, String> {
        let index = self.account_index(id)?;
        let account = &self.accounts[index];
        let warning = match config.provider() {
            Ok(provider) => provider.revoke(account).await.err(),
            Err(_) => Some(AuthError::Revocation.into()),
        };
        self.clear_tokens(store, index).await?;
        Ok(self.status(config, false, warning))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::fixtures::test_config;
    #[cfg(target_os = "macos")]
    use super::super::{AccountManagement, Authenticate, OAuth};
    use super::*;
    use serde_json::{Value, to_value};
    #[cfg(target_os = "macos")]
    use uuid::Uuid;

    fn registration(
        id: &str,
        subject: &str,
        scopes: &[&str],
        access_token: &str,
        refresh_token: Option<&str>,
    ) -> Registration {
        serde_json::from_value(serde_json::json!({
            "client_id": id,
            "subject": subject,
            "email": "shared@example.com",
            "tokens": {
                "access_token": access_token,
                "refresh_token": refresh_token,
                "id_token": "private-id-token",
                "nonce": "private-nonce",
                "expires_at": i64::MAX,
                "scopes": scopes
            }
        }))
        .unwrap()
    }

    fn account<'a>(status: &'a Value, id: &str) -> &'a Value {
        status["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()
    }

    #[test]
    fn same_email_accounts_report_their_own_permissions_without_exposing_credentials() {
        let config = test_config();
        let mut auth = Session::default();
        let plan = config.required_scopes;
        auth.connect(
            &config,
            None,
            registration(
                "personal",
                "private-personal",
                plan,
                "private-access",
                Some("private-refresh"),
            ),
        )
        .unwrap();
        auth.connect(
            &config,
            None,
            registration("work", "private-work", &plan[..1], "private-access", None),
        )
        .unwrap();

        let status = to_value(auth.status(&config, false, None)).unwrap();
        assert_eq!(status["active"], "work");
        let accounts = status["accounts"].as_array().unwrap();
        assert_eq!(accounts.len(), 2);
        for a in accounts {
            assert_eq!(a["email"], "shared@example.com");
            assert_eq!(a["signed_in"], true);
        }
        assert_eq!(account(&status, "personal")["plan_enabled"], true);
        assert_eq!(account(&status, "work")["plan_enabled"], false);
        assert!(!status.to_string().contains("private-"));
    }

    #[test]
    fn mismatched_sign_in_cannot_replace_or_activate_a_saved_account() {
        let config = test_config();
        let mut auth = Session::default();
        let plan = config.required_scopes;
        auth.connect(
            &config,
            None,
            registration("personal", "alice", plan, "private-access", None),
        )
        .unwrap();
        auth.connect(
            &config,
            None,
            registration("work", "bob", &plan[1..], "private-access", None),
        )
        .unwrap();
        let selected = Some(auth.account_index("personal").unwrap());
        assert!(
            auth.connect(
                &config,
                selected,
                registration("personal", "bob", &[], "private-access", None)
            )
            .is_err()
        );
        assert!(
            auth.connect(
                &config,
                selected,
                registration("other", "alice", &[], "private-access", None)
            )
            .is_err()
        );

        let status = to_value(auth.status(&config, false, None)).unwrap();
        assert_eq!(status["active"], "work");
        assert_eq!(status["accounts"].as_array().unwrap().len(), 2);
        assert_eq!(account(&status, "personal")["plan_enabled"], true);
        assert_eq!(account(&status, "work")["plan_enabled"], false);
    }

    #[cfg(target_os = "macos")]
    pub(crate) struct TestKeychain {
        config: OAuthConfig,
        app_id: String,
        dir: std::path::PathBuf,
    }

    #[cfg(target_os = "macos")]
    impl TestKeychain {
        pub(crate) fn new(config: OAuthConfig) -> Self {
            let app_id = format!("talksify.test.{}", Uuid::new_v4());
            let dir = std::env::temp_dir().join(&app_id);
            std::fs::create_dir(&dir).unwrap();
            Self {
                config,
                app_id,
                dir,
            }
        }

        pub(crate) async fn with_plan(config: OAuthConfig) -> Self {
            let keychain = Self::new(config);
            let (store, mut auth) = keychain.open().await;
            let plan = keychain.config.required_scopes;
            auth.connect(
                &keychain.config,
                None,
                registration("work", "bob", plan, "private-work-access", None),
            )
            .unwrap();
            auth.connect(
                &keychain.config,
                None,
                registration("personal", "alice", plan, "private-access", None),
            )
            .unwrap();
            store.save(&auth).await.unwrap();
            keychain
        }

        pub(crate) fn connection(&self) -> OAuth {
            OAuth::with_storage_dir(self.config.clone(), &self.app_id, Some(self.dir.clone()))
        }

        async fn open(&self) -> (Keychain, Session) {
            self.connection().store.open().await.unwrap()
        }

        pub(crate) async fn resume(&self, id: Option<&str>) -> Result<Value, String> {
            let status = self.connection().accounts(id.map(str::to_owned)).await?;
            Ok(to_value(status).unwrap())
        }
    }

    #[cfg(target_os = "macos")]
    impl Drop for TestKeychain {
        fn drop(&mut self) {
            super::super::keychain::tests::delete(&self.app_id, self.config.name);
            let dir = std::fs::remove_dir_all(&self.dir);
            if !std::thread::panicking() {
                dir.unwrap();
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn only_revoking_the_current_token_signs_out_a_reconnected_account() {
        let keychain = TestKeychain::with_plan(test_config()).await;
        let connection = keychain.connection();
        let earlier = connection.authorize(Some("personal")).await.unwrap();

        let (store, mut auth) = keychain.open().await;
        let selected = auth.account_index("personal").unwrap();
        let plan = keychain.config.required_scopes;
        let current_token = "private-replacement-access";
        let replacement = registration("personal", "alice", plan, current_token, None);
        auth.connect(&keychain.config, Some(selected), replacement)
            .unwrap();
        store.save(&auth).await.unwrap();
        drop(store);

        connection
            .invalidate(&earlier.account_id, &earlier.token)
            .await
            .unwrap();
        let restored = keychain.resume(None).await.unwrap();
        assert_eq!(restored["active"], "personal");
        assert_eq!(account(&restored, "personal")["signed_in"], true);
        assert_eq!(account(&restored, "personal")["plan_enabled"], true);

        connection
            .invalidate("personal", &current_token.into())
            .await
            .unwrap();
        let revoked = keychain.resume(None).await.unwrap();
        assert_eq!(revoked.get("active"), Some(&Value::Null));
        assert_eq!(account(&revoked, "personal")["signed_in"], false);
        assert_eq!(account(&revoked, "personal")["plan_enabled"], false);
        assert_eq!(account(&revoked, "work")["signed_in"], true);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn switching_and_signing_out_survive_reopening_without_losing_the_other_account() {
        let keychain = TestKeychain::new(test_config());
        let (store, mut auth) = keychain.open().await;
        let plan = keychain.config.required_scopes;
        auth.connect(
            &keychain.config,
            None,
            registration("personal", "alice", plan, "private-access", None),
        )
        .unwrap();
        auth.connect(
            &keychain.config,
            None,
            registration("work", "bob", &[], "private-access", None),
        )
        .unwrap();
        store.save(&auth).await.unwrap();
        drop(store);

        let switched = keychain.resume(Some("personal")).await.unwrap();
        assert_eq!(switched["active"], "personal");
        let restored = keychain.resume(None).await.unwrap();
        assert_eq!(restored["active"], "personal");
        assert_eq!(account(&restored, "personal")["plan_enabled"], true);

        let signed_out =
            to_value(keychain.connection().sign_out("personal").await.unwrap()).unwrap();
        assert_eq!(signed_out.get("active"), Some(&Value::Null));
        assert_eq!(account(&signed_out, "personal")["signed_in"], false);

        let restored = keychain.resume(None).await.unwrap();
        assert_eq!(restored.get("active"), Some(&Value::Null));
        let personal = account(&restored, "personal");
        assert_eq!(personal["email"], "shared@example.com");
        assert_eq!(personal["signed_in"], false);
        assert_eq!(personal["plan_enabled"], false);
        assert_eq!(account(&restored, "work")["signed_in"], true);
        assert!(keychain.resume(Some("personal")).await.is_err());

        let switched = keychain.resume(Some("work")).await.unwrap();
        assert_eq!(switched["active"], "work");
    }
}
