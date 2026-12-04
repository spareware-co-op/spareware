//! Accounts a server keeps itself: a password signs its owner in and is kept only as a hash; a
//! wrong password and an unknown address get one answer; tries are rationed per address on the
//! accounts' clock, from whichever computers they come; a common password is refused wherever one
//! is set; setting a password signs out whoever had the old one; an account turned off can't sign
//! in; the administrator role comes and goes through the directory's log. The program's
//! `permit` is a yes to everyone here, as in `people.rs`: the accounts' own checks are under test.

use kit_accounts::password::{ADDRESS_TRIES, LONGEST, SHORTEST, TRIES, TRY_EVERY};
use kit_accounts::sign_in::email_hash;
use kit_accounts::{Account, Accounts, PasswordError, SignInSettings, people};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::key::list;
use kit_store::memory::Memory;
use kit_store::{Kv, Place, Reader, Scope, StoreError, Txn};
use kit_sync::{Clock, Commands, Context, Orderers, Outcome, verify_log};
use serde_json::json;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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

/// A clock the test moves by hand.
#[derive(Default)]
struct Hand(AtomicU64);

impl Clock for Hand {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Office {
    store: Memory,
    clock: Arc<Hand>,
    accounts: Accounts<Memory, Everyone>,
}

const ANNA: &str = "anna@office.test";
const DAN: &str = "dan@office.test";
const GOOD: &str = "correct horse";
/// The computer the tries come from.
const CLIENT: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));

/// Another computer.
fn client(n: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(10, 0, 1, n))
}

impl Office {
    /// A started directory with Anna and Dan, neither with a password yet.
    async fn new() -> Self {
        let store = Memory::new();
        let clock = Arc::new(Hand(AtomicU64::new(1_000_000)));
        let orderers = Orderers::new(store.clone(), Arc::new(Everyone), clock.clone(), 50);
        let settings = SignInSettings {
            issuer: "http://localhost:9".to_owned(),
            client_id: String::new(),
            client_secret: String::new(),
            public_url: "http://localhost:8".to_owned(),
        };
        let accounts = Accounts::new(store.clone(), clock.clone(), settings, orderers);
        accounts.start_directory().await.unwrap();
        for (id, name, address) in [("anna", "Anna", ANNA), ("dan", "Dan", DAN)] {
            let args = json!({ "id": id, "name": name, "email_hash": email_hash(address) });
            accounts
                .edit_directory(&i("system"), "person.add", args)
                .await
                .unwrap();
        }
        Self {
            store,
            clock,
            accounts,
        }
    }

    async fn get(&self, place: Place) -> Option<Vec<u8>> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        snapshot.get(&place.key()).await.unwrap()
    }

    async fn sessions(&self) -> usize {
        let mut snapshot = self.store.snapshot().await.unwrap();
        snapshot.scan(&list::sessions()).await.unwrap().len()
    }

    async fn directory_entries(&self) -> u64 {
        let mut snapshot = self.store.snapshot().await.unwrap();
        verify_log(&mut snapshot, &Scope::Directory)
            .await
            .unwrap()
            .entries
    }

    fn later(&self, ms: u64) {
        self.clock.0.fetch_add(ms, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn a_password_signs_its_owner_in_and_is_kept_only_as_a_hash() {
    let office = Office::new().await;
    let anna = i("anna");
    assert!(!office.accounts.has_password(&anna).await.unwrap());
    office
        .accounts
        .set_password(&anna, GOOD, None, None)
        .await
        .unwrap();
    assert!(office.accounts.has_password(&anna).await.unwrap());
    let row = String::from_utf8(office.get(Place::Password(anna.clone())).await.unwrap()).unwrap();
    assert!(!row.contains(GOOD), "{row}");
    assert!(row.contains("$argon2id$v=19$m=19456,t=2,p=1$"), "{row}");
    // The address is read as the directory reads it: case and spaces around it don't matter.
    let token = office
        .accounts
        .sign_in_with_password(CLIENT, " Anna@Office.TEST ", GOOD)
        .await
        .unwrap();
    assert_eq!(
        office.accounts.session(&token).await.unwrap(),
        Some(anna.clone())
    );
    // Signing out ends that session only.
    let other = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
    office.accounts.sign_out(&token).await.unwrap();
    assert_eq!(office.accounts.session(&token).await.unwrap(), None);
    assert_eq!(office.accounts.session(&other).await.unwrap(), Some(anna));
    assert_eq!(office.sessions().await, 1);
}

#[tokio::test]
async fn one_password_kept_twice_is_two_hashes() {
    let office = Office::new().await;
    for person in ["anna", "dan"] {
        office
            .accounts
            .set_password(&i(person), GOOD, None, None)
            .await
            .unwrap();
    }
    let anna = office.get(Place::Password(i("anna"))).await.unwrap();
    let dan = office.get(Place::Password(i("dan"))).await.unwrap();
    assert_ne!(anna, dan, "each password is salted afresh");
}

#[tokio::test]
async fn a_wrong_password_and_an_unknown_address_get_one_answer_and_no_session() {
    let office = Office::new().await;
    office
        .accounts
        .set_password(&i("anna"), GOOD, None, None)
        .await
        .unwrap();
    for (address, password) in [
        (ANNA, "wrong horse"),
        (ANNA, ""),
        ("nobody@office.test", GOOD),
        // Dan is in the directory but has no password here.
        (DAN, GOOD),
        (DAN, ""),
    ] {
        let said = office
            .accounts
            .sign_in_with_password(CLIENT, address, password)
            .await;
        assert_eq!(said, Err(PasswordError::Mismatch), "{address} {password}");
    }
    assert_eq!(office.sessions().await, 0);
    assert_eq!(
        PasswordError::Mismatch.to_string(),
        "That address and password don't match an account here."
    );
}

#[tokio::test]
async fn tries_are_rationed_per_computer_at_each_address_on_the_accounts_clock() {
    let office = Office::new().await;
    for person in ["anna", "dan"] {
        office
            .accounts
            .set_password(&i(person), GOOD, None, None)
            .await
            .unwrap();
    }
    let (theirs, annas) = (client(1), client(2));
    for _ in 0..TRIES.get() {
        let said = office
            .accounts
            .sign_in_with_password(theirs, ANNA, "wrong")
            .await;
        assert_eq!(said, Err(PasswordError::Mismatch));
    }
    // That computer's tries at the address are used: even the right password is turned away,
    // unchecked.
    let said = office
        .accounts
        .sign_in_with_password(theirs, ANNA, GOOD)
        .await;
    assert_eq!(said, Err(PasswordError::TooMany));
    assert!(said.unwrap_err().to_string().contains("Too many tries"));
    // One computer can't lock a person out: Anna, at hers, signs in.
    office
        .accounts
        .sign_in_with_password(annas, ANNA, GOOD)
        .await
        .unwrap();
    // Another address has its own tries.
    office
        .accounts
        .sign_in_with_password(theirs, DAN, GOOD)
        .await
        .unwrap();
    // One more try comes back after a minute, and not a moment before.
    office.later(TRY_EVERY.as_millis() as u64 - 1);
    let said = office
        .accounts
        .sign_in_with_password(theirs, ANNA, GOOD)
        .await;
    assert_eq!(said, Err(PasswordError::TooMany));
    office.later(1);
    office
        .accounts
        .sign_in_with_password(theirs, ANNA, GOOD)
        .await
        .unwrap();
    // That was the one try back: the next waits another minute.
    let said = office
        .accounts
        .sign_in_with_password(theirs, ANNA, GOOD)
        .await;
    assert_eq!(said, Err(PasswordError::TooMany));
}

#[tokio::test]
async fn computers_past_an_addresss_cap_lock_it_until_the_operator_gives_a_new_password() {
    let office = Office::new().await;
    let anna = i("anna");
    office
        .accounts
        .set_password(&anna, GOOD, None, None)
        .await
        .unwrap();
    // Two computers spend all their tries at Anna's address, and reach its cap.
    let per_computer = u8::try_from(TRIES.get()).unwrap();
    assert_eq!(ADDRESS_TRIES.get(), 2 * TRIES.get());
    for computer in [client(1), client(2)] {
        for _ in 0..per_computer {
            let said = office
                .accounts
                .sign_in_with_password(computer, ANNA, "wrong")
                .await;
            assert_eq!(said, Err(PasswordError::Mismatch));
        }
    }
    let said = office
        .accounts
        .sign_in_with_password(client(3), ANNA, GOOD)
        .await;
    assert_eq!(said, Err(PasswordError::TooMany));
    // The operator's command gives her a new password, which lifts the cap.
    office
        .accounts
        .set_password(&anna, "a new one!", Some(ANNA), None)
        .await
        .unwrap();
    office
        .accounts
        .sign_in_with_password(client(3), ANNA, "a new one!")
        .await
        .unwrap();
}

#[tokio::test]
async fn a_new_password_is_eight_to_256_characters() {
    let office = Office::new().await;
    let anna = i("anna");
    let random = |length: usize| -> String { "x7#Qp2!k".chars().cycle().take(length).collect() };
    for bad in [random(SHORTEST - 1), random(LONGEST + 1)] {
        let said = office.accounts.set_password(&anna, &bad, None, None).await;
        assert!(matches!(said, Err(PasswordError::Refused(_))), "{said:?}");
    }
    assert!(office.get(Place::Password(anna.clone())).await.is_none());
    for good in [random(SHORTEST), random(LONGEST)] {
        office
            .accounts
            .set_password(&anna, &good, None, None)
            .await
            .unwrap();
        office
            .accounts
            .sign_in_with_password(CLIENT, ANNA, &good)
            .await
            .unwrap();
    }
    // The longest is checked when given as the current one, too.
    office
        .accounts
        .change_password(&anna, &random(LONGEST), GOOD, None)
        .await
        .unwrap();
}

/// Whether `said` is a password refused for being too easy to guess.
fn too_easy<T: std::fmt::Debug>(said: Result<T, PasswordError>) -> bool {
    match said {
        Err(PasswordError::Refused(why)) => why.contains("too easy to guess"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_common_password_is_refused_wherever_one_is_set() {
    let office = Office::new().await;
    let (system, anna) = (i("system"), i("anna"));
    assert!(too_easy(
        office
            .accounts
            .set_password(&anna, "Password1", None, None)
            .await
    ));
    // Nor one made of the person's address, when the caller has it to give.
    let address = Some("xavrelquintasz@office.test");
    assert!(too_easy(
        office
            .accounts
            .set_password(&anna, "xavrelquintasz", address, None)
            .await
    ));
    office
        .accounts
        .set_password(&anna, GOOD, None, None)
        .await
        .unwrap();
    assert!(too_easy(
        office
            .accounts
            .change_password(&anna, GOOD, "letmein!", None)
            .await
    ));
    assert!(too_easy(
        office
            .accounts
            .add_account(&system, "cara@office.test", "Cara", "qwerty123")
            .await
    ));
    // Nothing changed: Anna's password is the one she had, and Cara isn't there.
    office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
    let cara = office.accounts.person_of("cara@office.test").await.unwrap();
    assert_eq!(cara, None);
}

#[tokio::test]
async fn only_someone_in_the_directory_gets_a_password_and_never_the_servers_own_account() {
    let office = Office::new().await;
    for person in ["nobody", "system"] {
        let said = office
            .accounts
            .set_password(&i(person), GOOD, None, None)
            .await;
        assert_eq!(
            said,
            Err(PasswordError::Refused("There's no such person.".to_owned()))
        );
        assert!(office.get(Place::Password(i(person))).await.is_none());
    }
}

#[tokio::test]
async fn setting_a_password_signs_out_everyone_with_the_old_one_but_the_session_kept() {
    let office = Office::new().await;
    let (anna, dan) = (i("anna"), i("dan"));
    for person in [&anna, &dan] {
        office
            .accounts
            .set_password(person, GOOD, None, None)
            .await
            .unwrap();
    }
    let here = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
    let there = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
    let dans = office
        .accounts
        .sign_in_with_password(CLIENT, DAN, GOOD)
        .await
        .unwrap();
    office
        .accounts
        .set_password(&anna, "a new one!", None, Some(&here))
        .await
        .unwrap();
    assert_eq!(
        office.accounts.session(&here).await.unwrap(),
        Some(anna.clone())
    );
    assert_eq!(office.accounts.session(&there).await.unwrap(), None);
    assert_eq!(office.accounts.session(&dans).await.unwrap(), Some(dan));
    // Another person's session named as the one to keep keeps nothing of Anna's.
    office
        .accounts
        .set_password(&anna, "another one", None, Some(&dans))
        .await
        .unwrap();
    assert_eq!(office.accounts.session(&here).await.unwrap(), None);
    let said = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await;
    assert_eq!(said, Err(PasswordError::Mismatch));
    office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, "another one")
        .await
        .unwrap();
}

#[tokio::test]
async fn ones_own_password_changes_only_with_the_current_one() {
    let office = Office::new().await;
    let anna = i("anna");
    office
        .accounts
        .set_password(&anna, GOOD, None, None)
        .await
        .unwrap();
    let here = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
    let there = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
    let said = office
        .accounts
        .change_password(&anna, "not it at all", "a new one!", Some(&here))
        .await;
    assert_eq!(said, Err(PasswordError::Mismatch));
    assert_eq!(
        office.accounts.session(&there).await.unwrap(),
        Some(anna.clone())
    );
    office
        .accounts
        .change_password(&anna, GOOD, "a new one!", Some(&here))
        .await
        .unwrap();
    assert_eq!(
        office.accounts.session(&here).await.unwrap(),
        Some(anna.clone())
    );
    assert_eq!(office.accounts.session(&there).await.unwrap(), None);
    office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, "a new one!")
        .await
        .unwrap();
    // A new password that won't do is refused after the current one is checked, and changes
    // nothing.
    let said = office
        .accounts
        .change_password(&anna, "a new one!", "short", Some(&here))
        .await;
    assert!(matches!(said, Err(PasswordError::Refused(_))), "{said:?}");
    // Someone with no password here has no current one to give.
    let said = office
        .accounts
        .change_password(&i("dan"), "", "a new one!", None)
        .await;
    assert_eq!(said, Err(PasswordError::Mismatch));
    assert!(!office.accounts.has_password(&i("dan")).await.unwrap());
}

#[tokio::test]
async fn tries_at_ones_own_password_are_rationed_too() {
    let office = Office::new().await;
    let anna = i("anna");
    office
        .accounts
        .set_password(&anna, GOOD, None, None)
        .await
        .unwrap();
    for _ in 0..TRIES.get() {
        let said = office
            .accounts
            .change_password(&anna, "wrong", "a new one!", None)
            .await;
        assert_eq!(said, Err(PasswordError::Mismatch));
    }
    let said = office
        .accounts
        .change_password(&anna, GOOD, "a new one!", None)
        .await;
    assert_eq!(said, Err(PasswordError::TooMany));
    // The person's own ration is apart from the address's.
    office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
}

#[tokio::test]
async fn an_account_turned_off_cant_sign_in_until_it_gets_a_password_again() {
    let office = Office::new().await;
    let (anna, dan) = (i("anna"), i("dan"));
    for person in [&anna, &dan] {
        office
            .accounts
            .set_password(person, GOOD, None, None)
            .await
            .unwrap();
    }
    let annas = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await
        .unwrap();
    let dans = office
        .accounts
        .sign_in_with_password(CLIENT, DAN, GOOD)
        .await
        .unwrap();
    office.accounts.turn_off(&anna).await.unwrap();
    assert_eq!(office.accounts.session(&annas).await.unwrap(), None);
    assert_eq!(office.accounts.session(&dans).await.unwrap(), Some(dan));
    assert!(!office.accounts.has_password(&anna).await.unwrap());
    let said = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await;
    assert_eq!(said, Err(PasswordError::Mismatch));
    // Still in the directory, so it can be given a password again.
    assert!(office.get(Place::Person(anna.clone())).await.is_some());
    office
        .accounts
        .set_password(&anna, "back again", None, None)
        .await
        .unwrap();
    office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, "back again")
        .await
        .unwrap();
    // Only someone in the directory is turned off, and never the server's own account.
    for nobody in ["nobody", "system"] {
        let said = office.accounts.turn_off(&i(nobody)).await;
        let expected = PasswordError::Refused("There's no such person.".to_owned());
        assert_eq!(said, Err(expected), "{nobody}");
    }
}

#[tokio::test]
async fn adding_an_account_makes_a_person_who_signs_in_with_the_address() {
    let office = Office::new().await;
    let system = i("system");
    let before = office.directory_entries().await;
    let cara = office
        .accounts
        .add_account(&system, " cara@office.test ", " Cara ", GOOD)
        .await
        .unwrap();
    assert_eq!(office.directory_entries().await, before + 1);
    assert_eq!(
        office.accounts.person_of("CARA@office.test").await.unwrap(),
        Some(cara.clone())
    );
    let token = office
        .accounts
        .sign_in_with_password(CLIENT, "cara@office.test", GOOD)
        .await
        .unwrap();
    assert_eq!(
        office.accounts.session(&token).await.unwrap(),
        Some(cara.clone())
    );
    let listed = office.accounts.accounts().await.unwrap();
    assert!(listed.contains(&Account {
        id: cara,
        name: "Cara".to_owned(),
        administrator: false,
        password: true,
    }));
}

#[tokio::test]
async fn an_account_that_wont_do_adds_nobody() {
    let office = Office::new().await;
    let system = i("system");
    let before = office.directory_entries().await;
    for (address, name, password, words) in [
        (
            ANNA,
            "Anna again",
            GOOD,
            "anna@office.test is someone's address already.",
        ),
        (
            " Anna@Office.test",
            "Anna again",
            GOOD,
            "someone's address already",
        ),
        ("not an address", "Someone", GOOD, "isn't an email address"),
        ("new@office.test", "", GOOD, "A name is 1 to 100 characters"),
        (
            "new@office.test",
            "Two\nlines",
            GOOD,
            "A name is 1 to 100 characters",
        ),
        ("new@office.test", "New", "short", "at least 8 characters"),
    ] {
        let said = office
            .accounts
            .add_account(&system, address, name, password)
            .await;
        match said {
            Err(PasswordError::Refused(why)) => assert!(why.contains(words), "{why}"),
            other => panic!("{address}: {other:?}"),
        }
    }
    assert_eq!(office.directory_entries().await, before);
    assert_eq!(office.accounts.accounts().await.unwrap().len(), 2);
}

#[tokio::test]
async fn the_administrator_role_comes_and_goes_through_the_log() {
    let office = Office::new().await;
    let (system, anna, dan) = (i("system"), i("anna"), i("dan"));
    office
        .accounts
        .set_administrator(&system, &anna, true)
        .await
        .unwrap();
    assert!(office.get(Place::Admin(anna.clone())).await.is_some());
    // Anna, an administrator now, makes Dan one and takes it away again.
    office
        .accounts
        .set_administrator(&anna, &dan, true)
        .await
        .unwrap();
    assert!(office.get(Place::Admin(dan.clone())).await.is_some());
    office
        .accounts
        .set_administrator(&anna, &dan, false)
        .await
        .unwrap();
    assert!(office.get(Place::Admin(dan.clone())).await.is_none());
    // Every change is an entry of the directory's log, which replays.
    assert_eq!(office.directory_entries().await, 6);
    let listed = office.accounts.accounts().await.unwrap();
    let roles: Vec<(&str, bool)> = listed
        .iter()
        .map(|account| (account.name.as_str(), account.administrator))
        .collect();
    assert_eq!(roles, [("Anna", true), ("Dan", false)]);
}

#[tokio::test]
async fn nobody_takes_their_own_role_away_or_the_servers_and_nobody_gets_one_who_isnt_there() {
    let office = Office::new().await;
    let (system, anna) = (i("system"), i("anna"));
    office
        .accounts
        .set_administrator(&system, &anna, true)
        .await
        .unwrap();
    let refused = |said: Result<(), PasswordError>, words: &str| match said {
        Err(PasswordError::Refused(why)) => assert!(why.contains(words), "{why}"),
        other => panic!("{other:?}"),
    };
    refused(
        office.accounts.set_administrator(&anna, &anna, false).await,
        "your own administrator role",
    );
    assert!(office.get(Place::Admin(anna.clone())).await.is_some());
    for administrator in [false, true] {
        refused(
            office
                .accounts
                .set_administrator(&anna, &system, administrator)
                .await,
            "The server's own account keeps its role.",
        );
    }
    refused(
        office
            .accounts
            .set_administrator(&system, &system, false)
            .await,
        "The server's own account keeps its role.",
    );
    assert!(office.get(Place::Admin(system.clone())).await.is_some());
    refused(
        office
            .accounts
            .set_administrator(&anna, &i("nobody"), true)
            .await,
        "There's no such person.",
    );
    assert!(office.get(Place::Admin(i("nobody"))).await.is_none());
    // Granting oneself a role one has already changes nothing and is allowed.
    office
        .accounts
        .set_administrator(&anna, &anna, true)
        .await
        .unwrap();
    assert!(people::handles("person.admin"));
}

#[tokio::test]
async fn the_list_holds_everyone_but_the_servers_own_account_by_name() {
    let office = Office::new().await;
    let system = i("system");
    office
        .accounts
        .add_account(&system, "aaron@office.test", "Aaron", GOOD)
        .await
        .unwrap();
    office
        .accounts
        .set_password(&i("dan"), GOOD, None, None)
        .await
        .unwrap();
    office
        .accounts
        .set_administrator(&system, &i("dan"), true)
        .await
        .unwrap();
    let listed = office.accounts.accounts().await.unwrap();
    let seen: Vec<(&str, bool, bool)> = listed
        .iter()
        .map(|a| (a.name.as_str(), a.administrator, a.password))
        .collect();
    assert_eq!(
        seen,
        [
            ("Aaron", false, true),
            ("Anna", false, false),
            ("Dan", true, true)
        ]
    );
    assert!(listed.iter().all(|a| a.id.as_str() != "system"));
}

#[tokio::test]
async fn a_damaged_kept_password_is_an_error_not_a_yes() {
    let office = Office::new().await;
    let mut txn = office.store.begin().await.unwrap();
    txn.put(
        Place::Password(i("anna")).key(),
        kit_store::to_row(&json!({ "hash": "not a hash" })).unwrap(),
    )
    .await
    .unwrap();
    txn.commit().await.unwrap();
    let said = office
        .accounts
        .sign_in_with_password(CLIENT, ANNA, GOOD)
        .await;
    assert!(
        matches!(said, Err(PasswordError::Store(StoreError::Damaged(_)))),
        "{said:?}"
    );
    assert_eq!(office.sessions().await, 0);
}
