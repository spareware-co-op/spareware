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
//! - **Tries are rationed** per client, the computer the tries come from (an IPv6 one by its /64),
//!   at any addresses: [`CLIENT_TRIES`] at once, then one more each [`CLIENT_TRY_EVERY`]; per
//!   client at each address: [`TRIES`] at once, then one more each [`TRY_EVERY`]; and at each
//!   address from every client together: [`ADDRESS_TRIES`] at once, then one more each
//!   [`ADDRESS_TRY_EVERY`], more than any one client can reach there, so no one computer can lock a
//!   person out. All on the accounts' own clock, and none waits longer for more tries, which would
//!   keep a person locked out longer by whoever tries their address. A try over a ration checks
//!   nothing.
//! - **The work is bounded.** At most [`CHECKS_AT_ONCE`] hashes are worked out at once, each off the
//!   async threads and holding its turn until it is done, even when the request is given up on; at
//!   most [`WAITING_AT_MOST`] more wait, and past them a try is told to come back later. A password
//!   longer than any kept is answered at once, unhashed.
//! - **A new password** is [`SHORTEST`] to [`LONGEST`] characters, as NIST SP 800-63B asks, and not
//!   a common or expected one, which the same advice asks be refused: the `zxcvbn` crate judges
//!   that (see [`STRONG_ENOUGH`]), with no rules about kinds of characters. Setting one ends the
//!   person's other sessions. Turning an account off removes its password and ends every session,
//!   and a sign-in checked as either happens opens none.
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
use std::net::{IpAddr, Ipv6Addr};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::Semaphore;

/// The fewest characters a password may have.
pub const SHORTEST: usize = 8;
/// The most characters a password may have.
pub const LONGEST: usize = 256;
/// How many tries one client may make at one address at once, and a person at their own current
/// password.
pub const TRIES: NonZeroU32 = match NonZeroU32::new(5) {
    Some(tries) => tries,
    None => NonZeroU32::MIN,
};
/// How long until one more of those tries comes back, once they are used: a minute, as [`quota`]
/// says.
pub const TRY_EVERY: Duration = Duration::from_secs(60);
/// How many tries at one address every client together may make at once. One client reaches at
/// most [`TRIES`] there, then one a minute, and never more than its own six a minute anywhere; so
/// ten at once, then ten a minute, is beyond any one computer, and a person is locked out only
/// while two or more computers spend all their tries at their address, ten of them to keep it so.
/// It is kept per address and its current password, so a new password, from an administrator or
/// the operator's command, lifts it.
pub const ADDRESS_TRIES: NonZeroU32 = match NonZeroU32::new(10) {
    Some(tries) => tries,
    None => NonZeroU32::MIN,
};
/// How many more tries an address gets each minute, once its tries are used.
const ADDRESS_TRIES_A_MINUTE: NonZeroU32 = match NonZeroU32::new(10) {
    Some(tries) => tries,
    None => NonZeroU32::MIN,
};
/// How long until one more try at an address comes back, once its tries are used: ten a minute,
/// as [`address_quota`] says.
pub const ADDRESS_TRY_EVERY: Duration = Duration::from_secs(6);
// An address's ration stays beyond any one client's: more at once than a client has at it, and
// back sooner than a client's own tries come back anywhere.
const _: () = assert!(
    ADDRESS_TRIES.get() > TRIES.get() && ADDRESS_TRY_EVERY.as_secs() < CLIENT_TRY_EVERY.as_secs()
);
/// How many tries one client may make at once, at any addresses: enough for a few people signing
/// in at one computer, too few to try a password on every account.
pub const CLIENT_TRIES: NonZeroU32 = match NonZeroU32::new(10) {
    Some(tries) => tries,
    None => NonZeroU32::MIN,
};
/// How many more tries a client gets each minute, once its tries are used.
const CLIENT_TRIES_A_MINUTE: NonZeroU32 = match NonZeroU32::new(6) {
    Some(tries) => tries,
    None => NonZeroU32::MIN,
};
/// How long until one more try from a client comes back, once its tries are used: six a minute,
/// as [`client_quota`] says.
pub const CLIENT_TRY_EVERY: Duration = Duration::from_secs(10);
/// How many hashes are worked out at once; more wait their turn.
pub const CHECKS_AT_ONCE: usize = 2;
/// How many more may wait for a turn at a hash; past them a try is told to come back later.
pub const WAITING_AT_MOST: usize = 32;
/// Every this many tries, a ration forgets the keys whose tries are all back: each try costs the
/// same however many keys there are, and a ration holds only the keys tried lately.
const FORGET_EVERY: u64 = 1_000;
/// The least score of 0 to 4 the `zxcvbn` crate must give a new password: 2, which it gives a
/// password it estimates takes a million guesses or more. Below that are the common passwords,
/// words and names and their usual variations (`Password1`, `letmein!`), which NIST SP 800-63B
/// asks be refused; above it the advice is to let people choose. A 3 would refuse every password
/// of [`SHORTEST`] characters, however random.
pub const STRONG_ENOUGH: u8 = 2;
/// How many of a new password's characters `zxcvbn` judges: its work grows quickly with length,
/// and its authors advise a limit.
const JUDGED: usize = 100;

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
    /// Too many tries just now: at the address, from the client, or waiting for a turn.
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
/// What a person is told when there have been too many tries just now.
pub const TOO_MANY: &str = "Too many tries just now. Wait a minute, then try again.";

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

/// Each client's ration at each address, and each person's at their own password: [`TRIES`] at
/// once, then one more each minute ([`TRY_EVERY`]).
fn quota() -> Quota {
    Quota::per_minute(NonZeroU32::MIN).allow_burst(TRIES)
}

/// Each address's ration from every client together: [`ADDRESS_TRIES`] at once, then ten a minute
/// ([`ADDRESS_TRY_EVERY`]).
fn address_quota() -> Quota {
    Quota::per_minute(ADDRESS_TRIES_A_MINUTE).allow_burst(ADDRESS_TRIES)
}

/// Each client's ration: [`CLIENT_TRIES`] at once, then six a minute ([`CLIENT_TRY_EVERY`]).
fn client_quota() -> Quota {
    Quota::per_minute(CLIENT_TRIES_A_MINUTE).allow_burst(CLIENT_TRIES)
}

/// One ration of tries, kept per key.
pub(crate) struct Ration {
    limiter: RateLimiter<String, HashMapStateStore<String>, Ticks, NoOpMiddleware<Nanos>>,
    taken: AtomicU64,
}

impl Ration {
    fn new(quota: Quota, clock: Ticks) -> Self {
        Self {
            limiter: RateLimiter::new(quota, HashMapStateStore::default(), clock),
            taken: AtomicU64::new(0),
        }
    }

    /// Takes one try for `key`, or says there are none left just now.
    fn take(&self, key: &str) -> Result<(), PasswordError> {
        let taken = self.limiter.check_key(&key.to_owned());
        if self.taken.fetch_add(1, Ordering::Relaxed) % FORGET_EVERY == FORGET_EVERY - 1 {
            self.limiter.retain_recent();
        }
        taken.map_err(|_| PasswordError::TooMany)
    }
}

/// The key a client's tries are kept under: an IPv4 address whole, an IPv6 one by its first 64
/// bits, the block a home or an office is given, so a computer can't take a fresh ration by moving
/// within it. An IPv4 address written as IPv6 is the IPv4 address.
fn client_key(client: IpAddr) -> String {
    match client.to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("{}/64", Ipv6Addr::from(u128::from(v6) >> 64 << 64)),
    }
}

/// What guards the checking of passwords: the rations of tries (each client's, each client's at
/// each address, and each address's), the turns at working a hash out, and the places in line for
/// one.
pub(crate) struct Guard {
    tries: Ration,
    clients: Ration,
    addresses: Ration,
    turns: Arc<Semaphore>,
    places: Arc<Semaphore>,
}

impl Guard {
    pub(crate) fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            tries: Ration::new(quota(), Ticks(clock.clone())),
            clients: Ration::new(client_quota(), Ticks(clock.clone())),
            addresses: Ration::new(address_quota(), Ticks(clock)),
            turns: Arc::new(Semaphore::new(CHECKS_AT_ONCE)),
            places: Arc::new(Semaphore::new(CHECKS_AT_ONCE + WAITING_AT_MOST)),
        }
    }

    /// Takes one try from `client` (its key) at `address` (its hash), or says there are none left.
    /// The client's own ration comes first, so a client turned away uses up nobody's tries.
    fn take_try(&self, client: &str, address: &str) -> Result<(), PasswordError> {
        self.clients.take(client)?;
        self.tries.take(&format!("{address} {client}"))
    }

    /// Takes one of the tries every client together has at `address` (its hash) while `kept` is
    /// its password's hash, or says there are none left.
    fn take_address_try(&self, address: &str, kept: Option<&str>) -> Result<(), PasswordError> {
        self.addresses
            .take(&format!("{address} {}", kept.unwrap_or_default()))
    }

    /// Takes one of `person`'s own tries at their current password.
    fn take_own_try(&self, person: &Id) -> Result<(), PasswordError> {
        self.tries.take(&format!("person/{person}"))
    }

    /// Runs `work` off the async threads, in its turn. The turn and the place in line go with the
    /// work, so a request given up on holds them until its hash is done; with every place taken,
    /// the answer is to come back later.
    async fn in_turn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, PasswordError> {
        let place = Arc::clone(&self.places)
            .try_acquire_owned()
            .map_err(|_| PasswordError::TooMany)?;
        let turn = Arc::clone(&self.turns)
            .acquire_owned()
            .await
            .map_err(|e| StoreError::Unavailable(e.to_string()))?;
        let stopped = |e: tokio::task::JoinError| {
            StoreError::Unavailable(format!("a password check stopped: {e}"))
        };
        let done = tokio::task::spawn_blocking(move || {
            let done = work();
            drop((place, turn));
            done
        })
        .await
        .map_err(stopped)?;
        Ok(done)
    }

    /// Whether `password` is the one `hash` was made from; against the stand-in when there is no
    /// hash, so the answer is no after the same work.
    async fn fits(&self, password: &str, hash: Option<String>) -> Result<bool, PasswordError> {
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
    async fn hash(&self, password: &str) -> Result<String, PasswordError> {
        let mut salt = [0u8; 16];
        rand::rng().fill_bytes(&mut salt);
        let password = password.to_owned();
        let hash = self
            .in_turn(move || {
                let salt = SaltString::encode_b64(&salt).map_err(|e| e.to_string())?;
                let hash = hasher()?
                    .hash_password(password.as_bytes(), &salt)
                    .map_err(|e| e.to_string())?;
                Ok(hash.to_string())
            })
            .await?
            .map_err(|e: String| StoreError::Unavailable(format!("a password's hash: {e}")))?;
        Ok(hash)
    }
}

/// Argon2id with the settings above.
fn hasher() -> Result<Argon2<'static>, String> {
    let params = Params::new(MEMORY_KIB, PASSES, LANES, None).map_err(|e| e.to_string())?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Words anyone could know of a person, which their password mustn't lean on: the words of their
/// name, and their address and the part of it before the @, when it is known here.
fn known_words<'a>(name: &'a str, address: Option<&'a str>) -> Vec<&'a str> {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    if let Some(address) = address.map(str::trim) {
        words.push(address);
        words.extend(address.split_once('@').map(|(user, _)| user));
    }
    words
}

/// What is wrong with a new password, if anything: its length, or that it is easily guessed,
/// `zxcvbn` judging it beside `known`, words anyone could know of its owner.
fn password_problem(password: &str, known: &[&str]) -> Option<String> {
    let length = password.chars().count();
    if length < SHORTEST {
        return Some(format!("A password needs at least {SHORTEST} characters."));
    }
    if length > LONGEST {
        return Some(format!("A password can have at most {LONGEST} characters."));
    }
    let judged: String = password.chars().take(JUDGED).collect();
    if u8::from(zxcvbn::zxcvbn(&judged, known).score()) < STRONG_ENOUGH {
        return Some(
            "That password is too easy to guess. A few words that don't go together make a good one."
                .to_owned(),
        );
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

    /// The person, from the directory; refuses anyone who isn't in it, and the server's own
    /// account, which never signs in.
    async fn in_directory(&self, person: &Id) -> Result<Person, PasswordError> {
        let mut snapshot = self.kv.snapshot().await?;
        let found: Option<Person> =
            read_row(&mut snapshot, &Place::Person(person.clone()).key()).await?;
        match found {
            Some(found) if person.as_str() != SYSTEM => Ok(found),
            _ => Err(PasswordError::Refused("There's no such person.".to_owned())),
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

    /// Signs in from `client`, the network address of the computer the try comes from, with an
    /// address and a password, and returns the new session's cookie value.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Mismatch`] when they don't make an account here, [`PasswordError::TooMany`]
    /// when a ration of tries is used up just now or too many tries wait for a turn, and the
    /// store's.
    pub async fn sign_in_with_password(
        &self,
        client: IpAddr,
        address: &str,
        password: &str,
    ) -> Result<String, PasswordError> {
        let hashed = email_hash(address);
        self.passwords.take_try(&client_key(client), &hashed)?;
        if password.chars().count() > LONGEST {
            return Err(PasswordError::Mismatch);
        }
        let person = self.person_of(address).await?;
        let kept = match &person {
            Some(person) => self.kept(person).await?,
            None => None,
        };
        self.passwords.take_address_try(&hashed, kept.as_deref())?;
        let Some(person) = person else {
            self.passwords.fits(password, None).await?;
            return Err(PasswordError::Mismatch);
        };
        if !self.passwords.fits(password, kept.clone()).await? {
            return Err(PasswordError::Mismatch);
        }
        let token = self.open_session(person.clone()).await?;
        // The password may have been changed, or the account turned off, while it was checked:
        // their sessions were ended then, and this one, opened on the old password, ends now.
        if self.kept(&person).await? != kept {
            self.sign_out(&token).await?;
            return Err(PasswordError::Mismatch);
        }
        Ok(token)
    }

    /// Gives `person` this password in place of any they had, and ends their sessions but the one
    /// `keep` names: whoever had the old one is signed out. The new password is judged beside the
    /// person's name, and beside `address`, the one they sign in with, when the caller has it (the
    /// operator's command does; an administrator's reset names the person, whose address is kept
    /// only as a hash).
    ///
    /// # Errors
    ///
    /// [`PasswordError::Refused`] for a person who isn't in the directory, or a password too short,
    /// too long or too easy to guess; `TooMany` when too many hashes wait; and the store's.
    pub async fn set_password(
        &self,
        person: &Id,
        password: &str,
        address: Option<&str>,
        keep: Option<&str>,
    ) -> Result<(), PasswordError> {
        self.write_password(person, password, address, keep, None)
            .await
    }

    /// Writes `person`'s new password, as [`Self::set_password`] says. With `over`, only over that
    /// hash: a password checked and then changed or taken away by someone else (an administrator
    /// turning the account off, or giving it a new password) before this is written is
    /// [`PasswordError::Mismatch`], and nothing changes. A write between this read and the commit
    /// is refused by the store ([`StoreError::Conflict`]).
    async fn write_password(
        &self,
        person: &Id,
        password: &str,
        address: Option<&str>,
        keep: Option<&str>,
        over: Option<&str>,
    ) -> Result<(), PasswordError> {
        let found = self.in_directory(person).await?;
        if let Some(why) = password_problem(password, &known_words(&found.name, address)) {
            return Err(PasswordError::Refused(why));
        }
        let kept = Kept {
            hash: self.passwords.hash(password).await?,
        };
        let place = Place::Password(person.clone()).key();
        let mut txn = self.kv.begin().await?;
        if let Some(over) = over {
            let now: Option<Kept> = read_row(&mut txn, &place).await?;
            if now.map(|now| now.hash).as_deref() != Some(over) {
                txn.rollback().await?;
                return Err(PasswordError::Mismatch);
            }
        }
        txn.put(place, to_row(&kept)?).await?;
        txn.commit().await?;
        self.end_sessions(person, keep).await?;
        Ok(())
    }

    /// Changes one's own password: `current` must be the one kept now, and still be when the new
    /// one is written. Tries count against the person as sign-in tries count against an address.
    /// The session `keep` names stays. Only a hash of the person's address is kept, so the new
    /// password is judged beside their name.
    ///
    /// # Errors
    ///
    /// [`PasswordError::Mismatch`] when `current` isn't the person's password, or stops being it
    /// before the new one is written; `TooMany`, `Refused` as [`Self::set_password`], and the
    /// store's.
    pub async fn change_password(
        &self,
        person: &Id,
        current: &str,
        password: &str,
        keep: Option<&str>,
    ) -> Result<(), PasswordError> {
        self.passwords.take_own_try(person)?;
        if current.chars().count() > LONGEST {
            return Err(PasswordError::Mismatch);
        }
        let Some(kept) = self.kept(person).await? else {
            self.passwords.fits(current, None).await?;
            return Err(PasswordError::Mismatch);
        };
        if !self.passwords.fits(current, Some(kept.clone())).await? {
            return Err(PasswordError::Mismatch);
        }
        self.write_password(person, password, None, keep, Some(&kept))
            .await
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
            .or_else(|| password_problem(password, &known_words(name, Some(address))));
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
        self.set_password(&person, password, Some(address), None)
            .await?;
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
    use crate::SignInSettings;
    use kit_ops::Edit;
    use kit_store::Scope;
    use kit_store::memory::Memory;
    use kit_sync::{Context, Orderers, Outcome};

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

    fn hand() -> Arc<Hand> {
        Arc::new(Hand(AtomicU64::new(1_000_000)))
    }

    fn later(clock: &Hand, by: Duration) {
        clock
            .0
            .fetch_add(u64::try_from(by.as_millis()).unwrap(), Ordering::SeqCst);
    }

    const PLACES: usize = CHECKS_AT_ONCE + WAITING_AT_MOST;

    /// Every turn at a hash, held by the test until it lets them go.
    async fn every_turn(guard: &Guard) -> tokio::sync::OwnedSemaphorePermit {
        let turns = u32::try_from(CHECKS_AT_ONCE).unwrap();
        Arc::clone(&guard.turns)
            .acquire_many_owned(turns)
            .await
            .unwrap()
    }

    /// Waits until `done` says so, letting everything else run meanwhile; a minute at most.
    async fn until(done: impl Fn() -> bool) {
        let waited = tokio::time::timeout(Duration::from_secs(60), async {
            while !done() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
        waited.await.expect("waited a minute");
    }

    #[test]
    fn a_ration_forgets_the_keys_whose_tries_are_all_back_every_thousand_tries() {
        let clock = hand();
        let ration = Ration::new(quota(), Ticks(clock.clone()));
        for n in 0..500 {
            ration.take(&format!("old {n}")).unwrap();
        }
        // Every one of those is back ten minutes on, but nothing is forgotten before the
        // thousandth try.
        later(&clock, Duration::from_secs(600));
        for n in 0..499 {
            ration.take(&format!("new {n}")).unwrap();
        }
        assert_eq!(ration.limiter.len(), 999);
        // At it, the keys whose tries are all back are forgotten; those tried just now stay.
        ration.take("new 499").unwrap();
        assert_eq!(ration.limiter.len(), 500);
        // And not again until the next thousand.
        later(&clock, Duration::from_secs(600));
        for n in 0..999 {
            ration.take(&format!("newer {n}")).unwrap();
        }
        assert_eq!(ration.limiter.len(), 1_499);
        ration.take("newer 999").unwrap();
        assert_eq!(ration.limiter.len(), 1_000);
    }

    #[test]
    fn the_ration_is_five_tries_then_one_a_minute() {
        assert_eq!(quota().burst_size().get(), 5);
        assert_eq!(quota().burst_size(), TRIES);
        assert_eq!(quota().replenish_interval(), TRY_EVERY);
    }

    #[test]
    fn a_client_has_ten_tries_at_any_addresses_then_six_a_minute() {
        assert_eq!(client_quota().burst_size().get(), 10);
        assert_eq!(client_quota().burst_size(), CLIENT_TRIES);
        assert_eq!(client_quota().replenish_interval(), CLIENT_TRY_EVERY);
        let clock = hand();
        let guard = Guard::new(clock.clone());
        for n in 0..10 {
            guard.take_try("sprayer", &format!("address {n}")).unwrap();
        }
        assert_eq!(
            guard.take_try("sprayer", "last address"),
            Err(PasswordError::TooMany)
        );
        // Another client is apart.
        guard.take_try("another", "last address").unwrap();
        // One more try comes back to the client each ten seconds, and not a moment before.
        later(&clock, CLIENT_TRY_EVERY - Duration::from_millis(1));
        assert_eq!(
            guard.take_try("sprayer", "another address"),
            Err(PasswordError::TooMany)
        );
        later(&clock, Duration::from_millis(1));
        guard.take_try("sprayer", "another address").unwrap();
        assert_eq!(
            guard.take_try("sprayer", "a third address"),
            Err(PasswordError::TooMany)
        );
    }

    #[test]
    fn a_client_has_five_tries_at_each_address() {
        let guard = Guard::new(hand());
        for _ in 0..5 {
            guard.take_try("one", "anna").unwrap();
        }
        assert_eq!(guard.take_try("one", "anna"), Err(PasswordError::TooMany));
        // At another address, and from another client, there are tries still.
        guard.take_try("one", "dan").unwrap();
        for _ in 0..5 {
            guard.take_try("two", "anna").unwrap();
        }
    }

    #[test]
    fn an_address_has_ten_tries_from_every_client_then_ten_a_minute_until_its_password_changes() {
        assert_eq!(address_quota().burst_size().get(), 10);
        assert_eq!(address_quota().burst_size(), ADDRESS_TRIES);
        assert_eq!(address_quota().replenish_interval(), ADDRESS_TRY_EVERY);
        let clock = hand();
        let guard = Guard::new(clock.clone());
        for _ in 0..10 {
            guard.take_address_try("anna", Some("old hash")).unwrap();
        }
        let used = guard.take_address_try("anna", Some("old hash"));
        assert_eq!(used, Err(PasswordError::TooMany));
        // Another address, and the same one with a new password, are apart.
        guard.take_address_try("dan", Some("old hash")).unwrap();
        guard.take_address_try("anna", None).unwrap();
        guard.take_address_try("anna", Some("new hash")).unwrap();
        // One more comes back each six seconds.
        later(&clock, ADDRESS_TRY_EVERY - Duration::from_millis(1));
        let used = guard.take_address_try("anna", Some("old hash"));
        assert_eq!(used, Err(PasswordError::TooMany));
        later(&clock, Duration::from_millis(1));
        guard.take_address_try("anna", Some("old hash")).unwrap();
    }

    #[test]
    fn a_client_is_its_ipv4_address_or_its_ipv6_addresss_64() {
        let ip = |text: &str| -> IpAddr { text.parse().unwrap() };
        assert_eq!(client_key(ip("192.0.2.7")), "192.0.2.7");
        assert_eq!(client_key(ip("::ffff:192.0.2.7")), "192.0.2.7");
        assert_eq!(client_key(ip("2001:db8:1:2:3:4:5:6")), "2001:db8:1:2::/64");
        assert_eq!(client_key(ip("2001:db8:1:2:ffff::1")), "2001:db8:1:2::/64");
        assert_eq!(client_key(ip("2001:db8:1:3::1")), "2001:db8:1:3::/64");
        // Two computers in one /64 share a ration.
        let guard = Guard::new(hand());
        for n in 0..10 {
            let client = format!("2001:db8:1:2::{n:x}");
            let key = client_key(ip(&client));
            guard.take_try(&key, &format!("address {n}")).unwrap();
        }
        let same_64 = client_key(ip("2001:db8:1:2:aaaa::1"));
        assert_eq!(
            guard.take_try(&same_64, "last address"),
            Err(PasswordError::TooMany)
        );
        let next_64 = client_key(ip("2001:db8:1:3::1"));
        guard.take_try(&next_64, "last address").unwrap();
    }

    #[test]
    fn ones_own_tries_are_apart_from_any_clients_and_addresses() {
        let guard = Guard::new(hand());
        let anna = Id::parse("anna").unwrap();
        for _ in 0..5 {
            guard.take_own_try(&anna).unwrap();
        }
        assert_eq!(guard.take_own_try(&anna), Err(PasswordError::TooMany));
        guard.take_try("client", "anna's address").unwrap();
        guard.take_own_try(&Id::parse("dan").unwrap()).unwrap();
    }

    #[tokio::test]
    async fn a_check_given_up_on_keeps_its_turn_and_place_until_its_hash_is_done() {
        let guard = Guard::new(hand());
        tokio::select! {
            biased;
            () = until(|| guard.turns.available_permits() < CHECKS_AT_ONCE) => {}
            said = guard.fits("a password", None) => panic!("checked before given up: {said:?}"),
        }
        // Given up on mid-hash: the hash goes on, holding its turn and its place until it's done.
        assert_eq!(guard.turns.available_permits(), CHECKS_AT_ONCE - 1);
        assert_eq!(guard.places.available_permits(), PLACES - 1);
        until(|| guard.turns.available_permits() == CHECKS_AT_ONCE).await;
        assert_eq!(guard.places.available_permits(), PLACES);
    }

    #[tokio::test]
    async fn past_the_places_in_line_a_check_is_told_to_come_back_later() {
        let guard = Arc::new(Guard::new(hand()));
        let held = every_turn(&guard).await;
        let waiting: Vec<_> = (0..PLACES)
            .map(|_| {
                let guard = Arc::clone(&guard);
                tokio::spawn(async move { guard.fits("a password", None).await })
            })
            .collect();
        until(|| guard.places.available_permits() == 0).await;
        let at_once = Duration::from_secs(5);
        let said = tokio::time::timeout(at_once, guard.fits("a password", None)).await;
        assert_eq!(said.unwrap(), Err(PasswordError::TooMany));
        let said = tokio::time::timeout(at_once, guard.hash("a password")).await;
        assert_eq!(said.unwrap(), Err(PasswordError::TooMany));
        // A check given up on while it waits gives its place back, having had no turn.
        for one in &waiting {
            one.abort();
        }
        for one in waiting {
            assert!(one.await.unwrap_err().is_cancelled());
        }
        assert_eq!(guard.places.available_permits(), PLACES);
        drop(held);
        assert!(guard.fits("a password", None).await.is_ok());
    }

    #[test]
    fn a_new_password_is_eight_to_256_characters_counted_as_characters() {
        let fine = |password: &str| password_problem(password, &[]).is_none();
        // Eight characters no one would guess, and one fewer.
        assert!(fine("x7#Qp2!k"));
        assert!(!fine("x7#Qp2!"));
        // Eight characters, more bytes than that.
        assert!(fine("ä7#Qp2!k"));
        let long: String = "x7#Qp2!k".chars().cycle().take(LONGEST).collect();
        assert!(fine(&long));
        assert!(!fine(&format!("{long}x")));
        assert_eq!(
            password_problem("x7#Qp2!", &[]).unwrap(),
            "A password needs at least 8 characters."
        );
        assert_eq!(
            password_problem(&format!("{long}x"), &[]).unwrap(),
            "A password can have at most 256 characters."
        );
    }

    #[test]
    fn a_new_password_that_is_common_or_expected_is_refused() {
        let fine = |password: &str| password_problem(password, &[]).is_none();
        for common in [
            "Password1",
            "password",
            "qwerty123",
            "letmein!",
            "monkey123!",
        ] {
            let why = password_problem(common, &[]);
            assert!(why.unwrap().contains("too easy to guess"), "{common}");
        }
        // A long passphrase, and the least zxcvbn lets by: a 2, two common words.
        assert!(fine("correct horse battery staple"));
        assert!(fine("another one"));
        assert_eq!(u8::from(zxcvbn::zxcvbn("another one", &[]).score()), 2);
        // Only the first hundred characters are judged.
        let weak_then_strong = format!("{}{}", "a".repeat(JUDGED), "x7#Qp2!k");
        assert!(!fine(&weak_then_strong));
    }

    #[test]
    fn a_password_mustnt_lean_on_its_owners_name_or_address() {
        assert_eq!(
            known_words(" Xavrel  Quintasz ", Some(" xq@office.test ")),
            ["Xavrel", "Quintasz", "xq@office.test", "xq"]
        );
        assert_eq!(known_words("Xavrel", None), ["Xavrel"]);
        assert_eq!(password_problem("xavrelquintasz", &[]), None);
        let known = known_words("Xavrel Quintasz", None);
        assert!(password_problem("XavrelQuintasz", &known).is_some());
        let known = known_words("Someone", Some("xavrelquintasz@office.test"));
        assert!(password_problem("xavrelquintasz", &known).is_some());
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
            crate::people::apply(txn, context, edit).await
        }
    }

    const ANNA: &str = "anna@office.test";
    const GOOD: &str = "correct horse";
    const CLIENT: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 1));

    /// Accounts over `store`, as one server keeps them, with turns and rations of their own.
    fn accounts_over(store: &Memory) -> Accounts<Memory, Everyone> {
        let clock: Arc<dyn Clock> = hand();
        let orderers = Orderers::new(store.clone(), Arc::new(Everyone), clock.clone(), 50);
        let settings = SignInSettings {
            issuer: "http://localhost:9".to_owned(),
            client_id: String::new(),
            client_secret: String::new(),
            public_url: "http://localhost:8".to_owned(),
        };
        Accounts::new(store.clone(), clock, settings, orderers)
    }

    /// A store with Anna in its directory and her password, and the accounts over it.
    async fn office() -> (Memory, Accounts<Memory, Everyone>) {
        let store = Memory::new();
        let accounts = accounts_over(&store);
        accounts.start_directory().await.unwrap();
        let args = json!({ "id": "anna", "name": "Anna", "email_hash": email_hash(ANNA) });
        let system = Id::parse(SYSTEM).unwrap();
        accounts
            .edit_directory(&system, "person.add", args)
            .await
            .unwrap();
        let anna = Id::parse("anna").unwrap();
        accounts
            .set_password(&anna, GOOD, None, None)
            .await
            .unwrap();
        (store, accounts)
    }

    async fn sessions(store: &Memory) -> usize {
        let mut snapshot = store.snapshot().await.unwrap();
        snapshot.scan(&list::sessions()).await.unwrap().len()
    }

    #[tokio::test]
    async fn a_sign_in_checked_as_its_account_is_turned_off_or_given_a_new_password_opens_none() {
        for turned_off in [true, false] {
            let (store, accounts) = office().await;
            // Another server over the same store, with turns of its own, makes the change.
            let other = accounts_over(&store);
            let anna = Id::parse("anna").unwrap();
            let held = every_turn(&accounts.passwords).await;
            let change = async {
                // Once the sign-in has read the kept hash and waits for a turn to check it, the
                // account changes, and only then is the password checked.
                until(|| accounts.passwords.places.available_permits() < PLACES).await;
                if turned_off {
                    other.turn_off(&anna).await.unwrap();
                } else {
                    other
                        .set_password(&anna, "a new one!", None, None)
                        .await
                        .unwrap();
                }
                drop(held);
            };
            let (said, ()) =
                tokio::join!(accounts.sign_in_with_password(CLIENT, ANNA, GOOD), change);
            assert_eq!(said, Err(PasswordError::Mismatch), "{turned_off}");
            assert_eq!(sessions(&store).await, 0, "{turned_off}");
        }
    }

    #[tokio::test]
    async fn a_change_checked_as_its_account_is_turned_off_or_given_a_new_password_changes_nothing()
    {
        for turned_off in [true, false] {
            let (store, accounts) = office().await;
            // Another server over the same store, with turns of its own, makes the change.
            let other = accounts_over(&store);
            let anna = Id::parse("anna").unwrap();
            let held = every_turn(&accounts.passwords).await;
            let change = async {
                // Once Anna's change has read her password's hash and waits for a turn to check
                // it, an administrator changes the account, and only then is it checked.
                until(|| accounts.passwords.places.available_permits() < PLACES).await;
                if turned_off {
                    other.turn_off(&anna).await.unwrap();
                } else {
                    other
                        .set_password(&anna, "second password", None, None)
                        .await
                        .unwrap();
                }
                drop(held);
            };
            let changing = accounts.change_password(&anna, GOOD, "a new one!", None);
            let (said, ()) = tokio::join!(changing, change);
            assert_eq!(said, Err(PasswordError::Mismatch), "{turned_off}");
            // The administrator's change stands.
            if turned_off {
                assert!(!accounts.has_password(&anna).await.unwrap());
            } else {
                let mine = accounts.sign_in_with_password(CLIENT, ANNA, "a new one!");
                assert_eq!(mine.await, Err(PasswordError::Mismatch));
                let theirs = accounts.sign_in_with_password(CLIENT, ANNA, "second password");
                assert!(theirs.await.is_ok());
            }
        }
    }

    #[tokio::test]
    async fn a_password_longer_than_any_kept_is_answered_at_once_unhashed() {
        let (_store, accounts) = office().await;
        let anna = Id::parse("anna").unwrap();
        let _held = every_turn(&accounts.passwords).await;
        let long = "x".repeat(LONGEST + 1);
        let at_once = Duration::from_secs(5);
        let said =
            tokio::time::timeout(at_once, accounts.sign_in_with_password(CLIENT, ANNA, &long))
                .await;
        assert_eq!(said.unwrap(), Err(PasswordError::Mismatch));
        let said = tokio::time::timeout(
            at_once,
            accounts.change_password(&anna, &long, "a new one!", None),
        )
        .await;
        assert_eq!(said.unwrap(), Err(PasswordError::Mismatch));
    }
}
