#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };

    use rig::wire::Secret;
    use talksify_lib::authentication::{Access, Authenticate, Subscription};

    struct Accounts<'a> {
        active: &'a Mutex<&'static str>,
        tokens: Mutex<HashMap<&'static str, &'static str>>,
    }

    impl Authenticate for Accounts<'_> {
        async fn authorize(&self, bound: Option<&str>) -> Result<Access, String> {
            let id = bound.unwrap_or_else(|| *self.active.lock().unwrap());
            let tokens = self.tokens.lock().unwrap();
            let token = tokens.get(id).ok_or("Signed out")?;
            Ok(Access {
                account_id: id.to_owned(),
                email: None,
                token: (*token).to_owned().into(),
            })
        }

        async fn invalidate(&self, id: &str, token: &Secret) -> Result<(), String> {
            let mut tokens = self.tokens.lock().unwrap();
            if tokens.get(id).copied() == Some(token.expose()) {
                tokens.remove(id);
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn late_rejection_after_chat_reset_only_invalidates_the_original_account() {
        let active = Mutex::new("personal");
        let mut chat = Subscription::new(Arc::new(Accounts {
            active: &active,
            tokens: Mutex::new(HashMap::from([
                ("personal", "personal-token"),
                ("work", "work-token"),
            ])),
        }));
        let outstanding = chat.clone();
        let issued = chat.access_token().await.unwrap();
        assert_eq!(issued.expose(), "personal-token");

        *active.lock().unwrap() = "work";
        chat.reset();
        assert_eq!(chat.access_token().await.unwrap().expose(), "work-token");

        outstanding.invalidate(&issued).await.unwrap();
        assert!(outstanding.access_token().await.is_err());
        assert_eq!(chat.access_token().await.unwrap().expose(), "work-token");
    }
}
