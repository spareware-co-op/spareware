//! The directory's entries as they are taken, for a page that shows the directory live: a listener
//! hears every entry from when it starts listening, in the log's order, each with what it did, who
//! did it and whether it was turned back, and nothing from before. The program's `permit` is a yes
//! to everyone here, as in `people.rs`.

use kit_accounts::sign_in::email_hash;
use kit_accounts::{Accounts, SignInSettings, people};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::memory::Memory;
use kit_store::{Kv, Scope, StoreError};
use kit_sync::{Commands, Context, Orderers, Outcome, SystemClock};
use serde_json::json;
use std::sync::Arc;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

struct Everyone;

impl Commands<Memory> for Everyone {
    fn version(&self) -> u32 {
        1
    }

    async fn permit(&self, _: &Scope, _: &Edit) -> Result<Result<(), String>, StoreError> {
        Ok(Ok(()))
    }

    async fn apply(
        &self,
        txn: &mut <Memory as Kv>::Txn,
        context: &Context<'_>,
        edit: &Edit,
    ) -> Result<Outcome, StoreError> {
        people::apply(txn, context, edit).await
    }
}

/// A started directory.
async fn started() -> Accounts<Memory, Everyone> {
    let store = Memory::new();
    let orderers = Orderers::new(store.clone(), Arc::new(Everyone), Arc::new(SystemClock), 50);
    let settings = SignInSettings {
        issuer: "http://localhost:9".to_owned(),
        client_id: String::new(),
        client_secret: String::new(),
        public_url: "http://localhost:8".to_owned(),
    };
    let accounts = Accounts::new(store, Arc::new(SystemClock), settings, orderers);
    accounts.start_directory().await.unwrap();
    accounts
}

#[tokio::test]
async fn a_listener_hears_each_entry_from_when_it_starts_in_the_logs_order() {
    let accounts = started().await;
    let anna =
        json!({ "id": "anna", "name": "Anna", "email_hash": email_hash("anna@office.test") });
    accounts
        .edit_directory(&i("system"), "person.add", anna)
        .await
        .unwrap();

    let mut entries = accounts.directory_entries().await;
    // Nothing from before it listened.
    assert!(entries.is_empty());
    let dan = json!({ "id": "dan", "name": "Dan", "email_hash": email_hash("dan@office.test") });
    accounts
        .edit_directory(&i("system"), "person.add", dan)
        .await
        .unwrap();
    let own = json!({ "person": "anna", "admin": false });
    let said = accounts
        .try_directory(&i("anna"), "person.admin", own)
        .await;
    let turned_back = said.unwrap().unwrap_err();
    let first = entries.recv().await.unwrap();
    assert_eq!(
        (first.cmd.as_str(), first.author.as_str()),
        ("person.add", "system")
    );
    assert_eq!(first.args["id"], "dan");
    assert!(first.failed.is_none());
    let second = entries.recv().await.unwrap();
    assert_eq!(
        (second.cmd.as_str(), second.author.as_str()),
        ("person.admin", "anna")
    );
    assert_eq!(second.failed, Some(turned_back));
    assert!(second.seq > first.seq);
    assert!(entries.is_empty());
}
