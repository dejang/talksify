use std::time::Duration;

use tokio::sync::Notify;
use uuid::Uuid;

use super::{Accounts, OAuth};

#[derive(Default)]
pub struct SignIn(Notify);

impl SignIn {
    pub fn cancel(&self) {
        self.0.notify_waiters();
    }

    pub(super) async fn start(
        &self,
        connection: &OAuth,
        id: Option<String>,
        open: impl Fn(&str) -> Result<(), String> + Send + Sync,
    ) -> Result<Accounts, String> {
        let cancelled = self.0.notified();
        let (store, mut auth) = connection.open().await?;
        let config = &connection.config;
        if config.registration.is_some() && auth.host_id.is_empty() {
            auth.host_id = Uuid::new_v4().urn().to_string();
            store.save(&auth).await?;
        }
        let provider = config.provider()?;
        let selected = id.as_deref().map(|id| auth.account_index(id)).transpose()?;
        let existing = selected.map(|i| &auth.accounts[i]);
        let attempt = provider.sign_in(&auth.host_id, existing, open);
        let account = tokio::select! {
            biased;
            _ = cancelled => None,
            _ = tokio::time::sleep(Duration::from_secs(300)) => return Err("Sign-in timed out. Try again.".into()),
            result = attempt => Some(result?),
        };
        let Some(account) = account else {
            return Ok(auth.status(config, false, None));
        };
        let welcome = auth.connect(config, selected, account)?;
        store.save(&auth).await?;
        Ok(auth.status(config, welcome, None))
    }
}
