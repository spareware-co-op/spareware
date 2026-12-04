//! Accounts a server keeps itself, each signing in with a password: for an office's own server,
//! where no outside provider can be asked who someone is (Spare Construct's plan job 22.2, its note
//! CON-A23-F2-P1-office-server). A person signs in with the address the directory already knows
//! them by, as on the cloud, so one person keeps one identity wherever a project is kept.
//!
//! - **Only a hash is kept,** in the person's own row under `auth/` (kit-store's FORMAT.md), never
//!   in a log: like a session, a password is a secret that changes, and a log is kept forever
//!   (note K08). The hash is Argon2id with the settings OWASP's password storage advice gives for
//!   it (19 MiB, two passes, one lane), salted afresh for every password and written as a PHC
//!   string, which names its own settings, so a later change of settings still checks every
//!   password kept before it.
//! - **One answer for a wrong password and for an address nobody has,** after the same work: an
//!   address with no password is checked against a stand-in of the same settings.
//! - **Tries are rationed** per address: [`TRIES`] at once, then one more each [`TRY_EVERY`], on the
//!   accounts' own clock. A try over the ration checks nothing. At most [`CHECKS_AT_ONCE`] hashes
//!   are worked out at once, each off the async threads, so a flood of tries takes neither the
//!   server's memory nor its threads.
//! - **A new password** is [`SHORTEST`] to [`LONGEST`] characters, as NIST SP 800-63B asks, with
//!   no other rule. Setting one ends the person's other sessions; turning an account off removes
//!   its password and ends every session.
//!
//! Who may manage accounts is the program's to ask before it calls these: the kit holds no rules.
//! Adding an account and changing a role go through the directory's log, where the program's
//! `permit` answers again.

use crate::people::SYSTEM;
use crate::rows::Person;
use crate::sign_in::{Accounts, email_hash};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use governor::clock::Clock as GovernorClock;
use governor::middleware::NoOpMiddleware;
use governor::nanos::Nanos;
use governor::state::keyed::HashMapStateStore;
use governor::{Quota, RateLimiter};
use kit_core::Id;
use kit_store::key::list;
use kit_store::{Kv, Place, Reader, StoreError, Txn, read_row, scan_rows, to_row};
use kit_sync::{Clock, Commands};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use std::fmt;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;

/// The fewest characters a password may have.
pub const SHORTEST: usize = 8;
/// The most characters a password may have.
pub const LONGEST: usize = 256;
/// How many tries at one address may come at once.
pub const TRIES: NonZeroU32 = match NonZeroU32::new(5) {
    Some(tries) => tries,
    None => NonZeroU32::MIN,
};
/// How long until one more try at an address comes back, once its tries are used: a minute, as
/// [`quota`] says.
pub const TRY_EVERY: Duration = Duration::from_secs(60);
/// How many hashes are worked out at once; more wait their turn.
pub const CHECKS_AT_ONCE: usize = 2;
/// How many addresses' tries are remembered before those whose tries are all back are forgotten.
const REMEMBERED: usize = 10_000;

/// Argon2id's settings: memory in KiB, passes and lanes (OWASP's first choice for Argon2id).
const MEMORY_KIB: u32 = 19_456;
const PASSES: u32 = 2;
const LANES: u32 = 1;

/// The stand-in an address with no password is checked against: the same settings, a salt and an
/// answer no password gives, so the check costs what a real one costs and always fails.
fn stand_in() -> String {
    format!(
        "$argon2id$v=19$m={MEMORY_KIB},t={PASSES},p={LANES}${}${}",
        "A".repeat(22),
        "A".repeat(43)
    )
}

/// A password as kept: its hash, never the password.
#[derive(Serialize, Deserialize)]
struct Kept {
    hash: String,
}

/// Why a password, or an account, was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordError {
    /// The address and the password don't make an account here. Said the same for an address
    /// nobody has and for a wrong password.
    Mismatch,
    /// Too many tries at this address just now.
    TooMany,
    /// A change refused, in words a person can act on: a password too short, an address taken.
    Refused(String),
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for PasswordError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

/// What a person is told when an address and a password don't make an account here.
pub const MISMATCH: &str = "That address and password don't match an account here.";
/// What a person is told when an address's tries are used up just now.
pub const TOO_MANY: &str =
    "Too many tries at that address just now. Wait a minute, then try again.";

impl fmt::Display for PasswordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mismatch => f.write_str(MISMATCH),
            Self::TooMany => f.write_str(TOO_MANY),
            Self::Refused(why) => f.write_str(why),
            Self::Store(e) => write!(f, "{e}"),
        }
    }
}

/// One account, as an administrator sees it.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Account {
    #[serde(with = "kit_ops::id")]
    pub id: Id,
    pub name: String,
    /// Whether the person may change the directory and manage accounts.
    pub administrator: bool,
    /// Whether the person has a password here, so can sign in with one.
    pub password: bool,
}

/// The accounts' own clock, as the rationing of tries reads time.
#[derive(Clone)]
pub(crate) struct Ticks(Arc<dyn Clock>);

impl GovernorClock for Ticks {
    type Instant = Nanos;

    fn now(&self) -> Nanos {
        Nanos::from(Duration::from_millis(self.0.now_ms()))
    }
}

/// What guards the checking of passwords: each address's ration of tries, and the turns at
/// working a hash out.
pub(crate) struct Guard {
    tries: RateLimiter<String, HashMapStateStore<String>, Ticks, NoOpMiddleware<Nanos>>,
    turns: Semaphore,
}

/// Each address's ration: [`TRIES`] at once, then one more each minute ([`TRY_EVERY`]).
fn quota() -> Quota {
    Quota::per_minute(NonZeroU32::MIN).allow_burst(TRIES)
}

impl Guard {
    pub(crate) fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            tries: RateLimiter::new(quota(), HashMapStateStore::default(), Ticks(clock)),
            turns: Semaphore::new(CHECKS_AT_ONCE),
        }
    }

    /// Takes one try at `what` (an address's hash, or a person), or says there are none left.
    fn take_try(&self, what: &str) -> Result<(), PasswordError> {
        let taken = self.tries.check_key(&what.to_owned());
        if self.tries.len() > REMEMBERED {
            self.tries.retain_recent();
        }
        taken.map_err(|_| PasswordError::TooMany)
    }

    /// Runs `work` off the async threads, in its turn.
    async fn in_turn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, StoreError> {
        let _turn = self
            .turns
            .acquire()
            .await
            .map_err(|e| StoreError::Unavailable(e.to_string()))?;
        tokio::task::spawn_blocking(work)
            .await
            .map_err(|e| StoreError::Unavailable(format!("a password check stopped: {e}")))
    }

    /// Whether `password` is the one `hash` was made from; against the stand-in when there is no
    /// hash, so the answer is no after the same work.
    async fn fits(&self, password: &str, hash: Option<String>) -> Result<bool, StoreError> {
        let kept = hash.is_some();
        let hash = hash.unwrap_or_else(stand_in);
        let password = password.to_owned();
        let fits = self
            .in_turn(move || match PasswordHash::new(&hash) {
                Ok(parsed) => {
                    Ok(hasher()
                        .is_ok_and(|h| h.verify_password(password.as_bytes(), &parsed).is_ok()))
                }
                Err(e) => Err(StoreError::Damaged(format!("a kept password: {e}"))),
            })
            .await??;
        Ok(fits && kept)
    }

    /// The hash to keep for a new password: Argon2id, with a salt of its own.
    async fn hash(&self, password: &str) -> Result<String, StoreError> {
        let mut salt = [0u8; 16];
        rand::rng().fill_bytes(&mut salt);
        let password = password.to_owned();
        self.in_turn(move || {
            let salt = SaltString::encode_b64(&salt).map_err(|e| e.to_string())?;
            let hash = hasher()?
                .hash_password(password.as_bytes(), &salt)
                .map_err(|e| e.to_string())?;
            Ok(hash.to_string())
        })
        .await?
        .map_err(|e: String| StoreError::Unavailable(format!("a password's hash: {e}")))
    }
}

/// Argon2id with the settings above.
fn hasher() -> Result<Argon2<'static>, String> {
    let params = Params::new(MEMORY_KIB, PASSES, LANES, None).map_err(|e| e.to_string())?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// What is wrong with a new password, if anything.
fn password_problem(password: &str) -> Option<String> {
    let length = password.chars().count();
    if length < SHORTEST {
        return Some(format!("A password needs at least {SHORTEST} characters."));
    }
    if length > LONGEST {
        return Some(format!("A password can have at most {LONGEST} characters."));
    }
    None
}

/// What is wrong with an address a new account is to sign in with, if anything. Not a check that
/// the address takes mail: only that it is one address, as a person would type it.
fn address_problem(address: &str) -> Option<String> {
    let one = address.trim();
    let shaped = one.len() <= 254
        && !one.chars().any(char::is_whitespace)
        && one.split_once('@').is_some_and(|(user, place)| {
            !user.is_empty() && !place.is_empty() && !place.contains('@')
        });
    (!shaped).then(|| "That isn't an email address.".to_owned())
}

/// What is wrong with a new account's name, if anything.
fn name_problem(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Some("A name is 1 to 100 characters, on one line.".to_owned());
    }
    None
}

fn id_of(text: &str) -> Result<Id, StoreError> {
    Id::parse(text).map_err(|e| StoreError::Damaged(e.to_string()))
}

impl<K: Kv, C: Commands<K>> Accounts<K, C> {
    /// Who an address belongs to.
    ///
    /// # Errors
    ///
    /// The store's.
    pub async fn person_of(&self, address: &str) -> Result<Option<Id>, StoreError> {
        let place = Place::Email(id_of(&email_hash(address))?);
        let mut snapshot = self.kv.snapshot().await?;
        let owner: Option<String> = read_row(&mut snapshot, &place.key()).await?;
        owner.as_deref().map(id_of).transpose()
    }

    /// Refuses anyone who isn't in the directory, and the server's own account, which never signs
    /// in.
    async fn in_directory(&self, person: &Id) -> Result<(), PasswordError> {
        let mut snapshot = self.kv.snapshot().await?;
        let there = snapshot
            .get(&Place::Person(person.clone()).key())
            .await?
            .is_some();
        if there && person.as_str() != SYSTEM {
            Ok(())
        } else {
            Err(PasswordError::Refused("There's no such person.".to_owned()))
        }
    }

    async fn kept(&self, person: &Id) -> Result<Option<String>, StoreError> {
        let mut snapshot = self.kv.snapshot().await?;
        let kept: Option<Kept> =
            read_row(&mut snapshot, &Place::Password(person.clone()).key()).await?;
        Ok(kept.map(|kept| kept.hash))
    }

    /// Whether `person` has a password here.
    ///
    /// # Errors
    ///
    /// The store's.
    pub async fn has_password(&self, person: &Id) -> Result<bool, StoreError> {
        Ok(self.kept(person).await?.is_some())
    }

    /// Signs in with an address and a password, and returns the new session's cookie value.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Mismatch`] when they don't make an account here, [`PasswordError::TooMany`]
    /// when the address's tries are used up just now, and the store's.
    pub async fn sign_in_with_password(
        &self,
        address: &str,
        password: &str,
    ) -> Result<String, PasswordError> {
        self.passwords.take_try(&email_hash(address))?;
        let Some(person) = self.person_of(address).await? else {
            self.passwords.fits(password, None).await?;
            return Err(PasswordError::Mismatch);
        };
        let kept = self.kept(&person).await?;
        if self.passwords.fits(password, kept).await? {
            Ok(self.open_session(person).await?)
        } else {
            Err(PasswordError::Mismatch)
        }
    }

    /// Gives `person` this password in place of any they had, and ends their sessions but the one
    /// `keep` names: whoever had the old one is signed out.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Refused`] for a password too short or too long, or a person who isn't in
    /// the directory; and the store's.
    pub async fn set_password(
        &self,
        person: &Id,
        password: &str,
        keep: Option<&str>,
    ) -> Result<(), PasswordError> {
        if let Some(why) = password_problem(password) {
            return Err(PasswordError::Refused(why));
        }
        self.in_directory(person).await?;
        let kept = Kept {
            hash: self.passwords.hash(password).await?,
        };
        let mut txn = self.kv.begin().await?;
        txn.put(Place::Password(person.clone()).key(), to_row(&kept)?)
            .await?;
        txn.commit().await?;
        self.end_sessions(person, keep).await?;
        Ok(())
    }

    /// Changes one's own password: `current` must be the one kept now. Tries count against the
    /// person as sign-in tries count against an address. The session `keep` names stays.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Mismatch`] when `current` isn't the person's password, `TooMany`, `Refused`
    /// as [`Self::set_password`], and the store's.
    pub async fn change_password(
        &self,
        person: &Id,
        current: &str,
        password: &str,
        keep: Option<&str>,
    ) -> Result<(), PasswordError> {
        self.passwords.take_try(&format!("person/{person}"))?;
        let kept = self.kept(person).await?;
        if !self.passwords.fits(current, kept).await? {
            return Err(PasswordError::Mismatch);
        }
        self.set_password(person, password, keep).await
    }

    /// Turns an account off: its password goes and every session of it ends, so it can't sign in
    /// until someone gives it a password again. The person stays in the directory and its log.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Refused`] for someone who isn't in the directory, and the store's.
    pub async fn turn_off(&self, person: &Id) -> Result<(), PasswordError> {
        self.in_directory(person).await?;
        let mut txn = self.kv.begin().await?;
        txn.delete(Place::Password(person.clone()).key()).await?;
        txn.commit().await?;
        self.end_sessions(person, None).await?;
        Ok(())
    }

    /// Adds an account: a new person in the directory, through its log as `author`, signing in
    /// with `address` and `password`. Returns the person.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Refused`] for an address, name or password that won't do, an address that
    /// is someone's already, or an edit the directory turns back; and the store's.
    pub async fn add_account(
        &self,
        author: &Id,
        address: &str,
        name: &str,
        password: &str,
    ) -> Result<Id, PasswordError> {
        let why = address_problem(address)
            .or_else(|| name_problem(name))
            .or_else(|| password_problem(password));
        if let Some(why) = why {
            return Err(PasswordError::Refused(why));
        }
        if self.person_of(address).await?.is_some() {
            return Err(PasswordError::Refused(format!(
                "{} is someone's address already.",
                address.trim()
            )));
        }
        let mut random = [0u8; 10];
        rand::rng().fill_bytes(&mut random);
        let person = Id::from_time_and_random(self.clock.now_ms(), random);
        let args = json!({
            "id": person.as_str(),
            "name": name.trim(),
            "email_hash": email_hash(address),
        });
        self.try_directory(author, "person.add", args)
            .await?
            .map_err(PasswordError::Refused)?;
        self.set_password(&person, password, None).await?;
        Ok(person)
    }

    /// Makes `person` an administrator, or a member only, through the directory's log as
    /// `author`.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Refused`] with the directory's reason when it turns the edit back (one's
    /// own role taken away, the server's own account, nobody of that name); and the store's.
    pub async fn set_administrator(
        &self,
        author: &Id,
        person: &Id,
        administrator: bool,
    ) -> Result<(), PasswordError> {
        let args = json!({ "person": person.as_str(), "admin": administrator });
        self.try_directory(author, "person.admin", args)
            .await?
            .map_err(PasswordError::Refused)
    }

    /// Everyone in the directory but the server's own account, by name.
    ///
    /// # Errors
    ///
    /// The store's.
    pub async fn accounts(&self) -> Result<Vec<Account>, StoreError> {
        let mut snapshot = self.kv.snapshot().await?;
        let ids = |pairs: Vec<kit_store::Pair>, prefix: &kit_store::Prefix| -> BTreeSet<String> {
            pairs
                .iter()
                .filter_map(|(key, _)| prefix.rest(key).map(str::to_owned))
                .collect()
        };
        let admins = ids(snapshot.scan(&list::admins()).await?, &list::admins());
        let passwords = ids(snapshot.scan(&list::passwords()).await?, &list::passwords());
        let people: Vec<Person> = scan_rows(&mut snapshot, &list::people()).await?;
        let mut accounts: Vec<Account> = people
            .into_iter()
            .filter(|person| person.id.as_str() != SYSTEM)
            .map(|person| Account {
                administrator: admins.contains(person.id.as_str()),
                password: passwords.contains(person.id.as_str()),
                id: person.id,
                name: person.name,
            })
            .collect();
        accounts.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        Ok(accounts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn the_stand_in_is_a_hash_of_the_kept_settings_that_nothing_fits() {
        let stand_in = stand_in();
        let parsed = PasswordHash::new(&stand_in).unwrap();
        assert_eq!(parsed.algorithm.as_str(), "argon2id");
        let params = Params::try_from(&parsed).unwrap();
        assert_eq!(
            (params.m_cost(), params.t_cost(), params.p_cost()),
            (MEMORY_KIB, PASSES, LANES)
        );
        for password in ["", "password", "AAAAAAAA"] {
            assert!(
                hasher()
                    .unwrap()
                    .verify_password(password.as_bytes(), &parsed)
                    .is_err()
            );
        }
    }

    /// A clock the test moves by hand.
    struct Hand(AtomicU64);

    impl Clock for Hand {
        fn now_ms(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn addresses_whose_tries_are_all_back_are_forgotten_only_past_the_number_remembered() {
        let clock = Arc::new(Hand(AtomicU64::new(1_000_000)));
        let guard = Guard::new(clock.clone());
        for n in 0..REMEMBERED - 1 {
            guard.take_try(&n.to_string()).unwrap();
        }
        assert_eq!(guard.tries.len(), REMEMBERED - 1);
        // Every one of those tries is back ten minutes on, but up to the number remembered nothing
        // is forgotten.
        clock.0.fetch_add(10 * 60_000, Ordering::SeqCst);
        guard.take_try("a").unwrap();
        assert_eq!(guard.tries.len(), REMEMBERED);
        // Past it, every address whose tries are all back is forgotten; those tried just now stay.
        guard.take_try("b").unwrap();
        assert_eq!(guard.tries.len(), 2);
    }

    #[test]
    fn the_ration_is_five_tries_then_one_a_minute() {
        assert_eq!(quota().burst_size().get(), 5);
        assert_eq!(quota().burst_size(), TRIES);
        assert_eq!(quota().replenish_interval(), TRY_EVERY);
    }

    #[test]
    fn a_new_password_is_eight_to_256_characters_counted_as_characters() {
        assert!(password_problem("seven77").is_some());
        assert!(password_problem("eight888").is_none());
        // Eight characters, more bytes than that.
        assert!(password_problem("ääääääää").is_none());
        assert!(password_problem("äääääää").is_some());
        assert!(password_problem(&"x".repeat(256)).is_none());
        assert!(password_problem(&"x".repeat(257)).is_some());
    }

    #[test]
    fn an_address_is_one_address_as_typed() {
        for good in ["anna@office.test", " anna@office.test ", "a@b"] {
            assert_eq!(address_problem(good), None, "{good}");
        }
        let long = format!("{}@b.test", "a".repeat(247));
        assert_eq!(long.len(), 254);
        assert_eq!(address_problem(&long), None);
        for bad in [
            "",
            "anna",
            "@office.test",
            "anna@",
            "anna@office@test",
            "an na@office.test",
            "anna@off\tice.test",
            &format!("{}@b.test", "a".repeat(248)),
        ] {
            assert!(address_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn a_name_is_one_line_of_one_to_a_hundred_characters() {
        assert_eq!(name_problem("Anna"), None);
        assert_eq!(name_problem(&"n".repeat(100)), None);
        for bad in ["", "   ", "An\nna", &"n".repeat(101)] {
            assert!(name_problem(bad).is_some(), "{bad:?}");
        }
    }
}
