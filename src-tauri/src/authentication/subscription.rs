use std::sync::Arc;

use rig::wire::Secret;
use tokio::sync::Mutex;

use super::{Authenticate, OAuth};

pub struct Subscription<A = OAuth> {
    auth: Arc<A>,
    account: Arc<Mutex<Option<String>>>,
}

impl<A> Clone for Subscription<A> {
    fn clone(&self) -> Self {
        Self {
            auth: self.auth.clone(),
            account: self.account.clone(),
        }
    }
}

impl<A: Authenticate> Subscription<A> {
    pub fn new(auth: Arc<A>) -> Self {
        Self {
            auth,
            account: Arc::default(),
        }
    }

    pub fn reset(&mut self) {
        self.account = Arc::default();
    }

    pub async fn access_token(&self) -> Result<Secret, String> {
        let mut bound = self.account.lock().await;
        let account = self.auth.authorize(bound.as_deref()).await?;
        if bound.is_none() {
            *bound = Some(account.account_id);
        }
        Ok(account.token)
    }

    pub async fn invalidate(&self, token: &Secret) -> Result<(), String> {
        let bound = self.account.lock().await;
        let Some(id) = bound.as_deref() else {
            return Ok(());
        };
        self.auth.invalidate(id, token).await
    }
}
