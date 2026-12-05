//! Accounts this server keeps itself, for an office's own server with no internet (plan job 22.2,
//! note CON-A23-F2-P1-office-server). With the `sign_in` setting at `password`, people sign in on
//! this server's own page with their email address and a password, and no outside sign-in is
//! asked anything; the cloud's default, OpenID Connect, is unchanged.
//!
//! Everything of it is here, registering itself: the sign-in page and its form, the routes through
//! which administrators manage accounts and a person changes their own password, and the
//! operator's `account` command, which makes the first administrator when the server is installed.
//! The rules are the kit's (`kit_accounts::password`): only a hash of a password is kept, tries
//! are rationed per computer, per computer at each address and per address ([`client_of`] says
//! which computer, through the shipped layout's own proxy too), one answer for a wrong password
//! and an unknown address. Who may manage accounts is Cedar's `directory.edit`: the
//! administrators, a role given and taken through the directory's log (`person.admin`). Every
//! route here refuses a request another site's page sent (`crate::http::from_here_only`) and one
//! bigger than a few KiB.
//!
//! Not done here, and why: the page's own screens for these routes (an office administrator's
//! page, and a person's "change password"), which are the next piece of 22.2; https on an office's
//! network, which needs the office's own certificate (until then a password crosses the office's
//! network as the page does).

use crate::http::{ApiError, COOKIE, Me, Shared, from_here_only, id, session_cookie};
use crate::service::Refusal;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router, middleware};
use axum_extra::extract::CookieJar;
use clap::{Subcommand, ValueEnum};
use construct_api::cloud::Target;
use kit_accounts::password::{MISMATCH, TOO_MANY};
use kit_accounts::{PasswordError, SYSTEM};
use kit_core::Id;
use kit_store::StoreError;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, IsTerminal};
use std::net::{IpAddr, SocketAddr};

/// How people sign in to this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SignIn {
    /// Through the OpenID Connect provider the settings name: the cloud's way.
    Openid,
    /// With the accounts this server keeps itself, each with a password: an office's own server,
    /// with no internet.
    Password,
}

/// A person's role on this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Manages accounts and the directory: hubs, projects, teams and who is on them.
    Administrator,
    /// Works on the projects they are on.
    Member,
}

/// The most a request about accounts may carry: an address, a name and two passwords, each as long
/// as allowed with every character escaped, fit in it.
const LARGEST_ASK: usize = 8 * 1024;

/// This part's routes. Each refuses a request another site's page sent, and one bigger than
/// [`LARGEST_ASK`], unread.
pub fn routes(app: &Shared) -> Router<Shared> {
    Router::new()
        .route("/auth/password", post(sign_in))
        .route("/api/me/password", post(change_own))
        .route("/api/accounts", get(list).post(add))
        .route("/api/accounts/{person}/password", post(reset))
        .route("/api/accounts/{person}/role", post(role))
        .route("/api/accounts/{person}/off", post(turn_off))
        .route_layer(middleware::from_fn_with_state(app.clone(), from_here_only))
        .layer(DefaultBodyLimit::max(LARGEST_ASK))
}

/// The design's tokens, the one shared look (design/DESIGN.md), held in the page itself so it loads
/// nothing from anywhere.
const TOKENS: &str = include_str!("../../../../design/tokens.css");

const PAGE_TOP: &str = r#"<!doctype html>
<html lang="en" data-app="construct">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Sign in: Spare Construct</title>
<style>
"#;

const PAGE_STYLE: &str = r#"
body { margin: 0; background: var(--page); color: var(--ink); font: var(--text)/1.5 var(--font-ui); }
main { max-width: 340px; margin: calc(var(--space) * 10) auto; padding: calc(var(--space) * 3);
  background: var(--panel); border: 1px solid var(--hairline); border-radius: var(--radius); }
h1 { display: flex; align-items: center; gap: var(--space); margin: 0 0 var(--space); font-size: 15px; font-weight: 600; }
h1::before { content: ""; width: 14px; height: 14px; background: var(--app); border-radius: var(--radius); }
p { margin: 0 0 calc(var(--space) * 2); color: var(--ink-2); }
label { display: block; margin: 0 0 calc(var(--space) * 2); font-weight: 600; }
input { display: block; box-sizing: border-box; width: 100%; margin-top: calc(var(--space) / 2); padding: var(--space);
  font: inherit; color: var(--ink); background: var(--panel); border: 1px solid var(--rule); border-radius: var(--radius); }
button { width: 100%; padding: var(--space); font: inherit; font-weight: 600; color: var(--ink); background: var(--app);
  border: 0; border-radius: var(--radius); cursor: pointer; }
input:focus, button:focus { outline: 2px solid var(--app-strong); outline-offset: 1px; }
.note { padding: var(--space); color: var(--ink); background: var(--danger-tint); border-left: 3px solid var(--danger); }
</style>
</head>
<body>
<main>
<h1>Spare Construct</h1>
<p>Sign in with your email address and the password this office's administrator gave you.</p>
"#;

const PAGE_FORM: &str = r#"<form method="post" action="/auth/password">
<label>Email address<input name="address" type="email" autocomplete="username" required autofocus></label>
<label>Password<input name="password" type="password" autocomplete="current-password" required></label>
<button type="submit">Sign in</button>
</form>
</main>
</body>
</html>
"#;

/// The page loads nothing and posts only here, and no other site may show it in a frame.
const PAGE_POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'";

/// This server's own sign-in page, with a note above the form when there is one. The note is one
/// of this program's own sentences, never anything a request brought.
#[must_use]
pub fn sign_in_page(note: Option<&'static str>) -> Response {
    let note = note.map_or_else(String::new, |note| {
        format!("<p class=\"note\" role=\"alert\">{note}</p>\n")
    });
    let page = [PAGE_TOP, TOKENS, PAGE_STYLE, &note, PAGE_FORM].concat();
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, PAGE_POLICY),
        ],
        page,
    )
        .into_response()
}

/// What the sign-in form sends.
#[derive(Deserialize)]
struct SignInForm {
    address: String,
    password: String,
}

/// The sign-in form: a session and back to the page, or the form again saying why not. Tries are
/// rationed per computer ([`client_of`]) and per address.
async fn sign_in(
    State(app): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    jar: CookieJar,
    Form(form): Form<SignInForm>,
) -> Result<Response, ApiError> {
    if app.settings.sign_in != SignIn::Password {
        return Err(ApiError(Refusal::NotFound));
    }
    let client = client_of(peer.ip(), &headers, &app.settings.trusted_proxies);
    let said = app
        .service
        .accounts
        .sign_in_with_password(client, &form.address, &form.password)
        .await;
    let (status, note) = match said {
        Ok(token) => {
            let cookie = session_cookie(&app.settings, token);
            return Ok((jar.add(cookie), Redirect::to("/")).into_response());
        }
        Err(PasswordError::TooMany) => (StatusCode::TOO_MANY_REQUESTS, TOO_MANY),
        Err(PasswordError::Store(e)) => return Err(ApiError(Refusal::Failed(e))),
        Err(PasswordError::Mismatch | PasswordError::Refused(_)) => {
            (StatusCode::UNAUTHORIZED, MISMATCH)
        }
    };
    Ok((status, sign_in_page(Some(note))).into_response())
}

/// The computer a sign-in came from, whose tries are rationed together: the address the request
/// came from, or, when that is a proxy the server trusts (`trusted_proxies`: the shipped layout's
/// own Caddy, on this computer, unless named), the computer the proxy says it passed the request
/// on for, the last address in its `X-Forwarded-For`, the one it added itself. Another address's
/// header is not believed, or a computer could name itself many to get more tries.
fn client_of(peer: IpAddr, headers: &HeaderMap, trusted: &[IpAddr]) -> IpAddr {
    if trusted.contains(&peer.to_canonical())
        && let Ok(client) = client_ip::rightmost_x_forwarded_for(headers)
    {
        return client;
    }
    peer
}

/// Why a request about accounts was refused: the server's own refusals, or the accounts'.
enum Answer {
    Api(ApiError),
    Accounts(PasswordError),
}

impl From<ApiError> for Answer {
    fn from(e: ApiError) -> Self {
        Self::Api(e)
    }
}

impl From<PasswordError> for Answer {
    fn from(e: PasswordError) -> Self {
        Self::Accounts(e)
    }
}

impl From<StoreError> for Answer {
    fn from(e: StoreError) -> Self {
        Self::Api(ApiError(Refusal::Failed(e)))
    }
}

/// A refusal of the accounts, as an answer: too many tries is its own status, so a page can wait.
impl IntoResponse for Answer {
    fn into_response(self) -> Response {
        let refusal = match self {
            Self::Api(e) => return e.into_response(),
            Self::Accounts(PasswordError::TooMany) => {
                let said = Json(json!({ "error": TOO_MANY }));
                return (StatusCode::TOO_MANY_REQUESTS, said).into_response();
            }
            Self::Accounts(PasswordError::Mismatch) => {
                Refusal::Refused("That isn't your current password.".to_owned())
            }
            Self::Accounts(PasswordError::Refused(why)) => Refusal::Bad(why),
            Self::Accounts(PasswordError::Store(e)) => Refusal::Failed(e),
        };
        ApiError(refusal).into_response()
    }
}

/// Refuses, on a server that signs people in through a provider, what only a server keeping
/// passwords does.
fn keeps_passwords(app: &Shared) -> Result<(), ApiError> {
    if app.settings.sign_in == SignIn::Password {
        return Ok(());
    }
    Err(ApiError(Refusal::Bad(
        "This server signs people in through its sign-in provider and keeps no passwords."
            .to_owned(),
    )))
}

/// What a member asking to manage accounts is told.
const ACCOUNTS_ONLY: &str = "Only an administrator can manage accounts.";

/// Refuses anyone but an administrator (Cedar's `directory.edit`), in `words`: one check for every
/// administrator's route, here and in `crate::administration`.
pub(crate) async fn administrator(app: &Shared, person: &Id, words: &str) -> Result<(), ApiError> {
    let allowed = app
        .service
        .access
        .allowed(person, "directory.edit", Target::Directory, None)
        .await?;
    if allowed {
        return Ok(());
    }
    Err(ApiError(Refusal::Refused(words.to_owned())))
}

/// The session the request came with, which a password change keeps.
fn this_session(jar: &CookieJar) -> Option<String> {
    jar.get(COOKIE).map(|cookie| cookie.value().to_owned())
}

#[derive(Deserialize)]
struct OwnPassword {
    current: String,
    password: String,
}

/// A person changes their own password, giving the current one; their other sessions end.
async fn change_own(
    State(app): State<Shared>,
    Me(me): Me,
    jar: CookieJar,
    Json(asked): Json<OwnPassword>,
) -> Result<Json<Value>, Answer> {
    keeps_passwords(&app)?;
    let keep = this_session(&jar);
    app.service
        .accounts
        .change_password(&me, &asked.current, &asked.password, keep.as_deref())
        .await?;
    Ok(Json(json!({ "changed": true })))
}

/// Everyone, with their role and whether they have a password here.
async fn list(State(app): State<Shared>, Me(me): Me) -> Result<Json<Value>, Answer> {
    administrator(&app, &me, ACCOUNTS_ONLY).await?;
    let accounts = app.service.accounts.accounts().await?;
    Ok(Json(json!({ "accounts": accounts })))
}

#[derive(Deserialize)]
struct NewAccount {
    address: String,
    name: String,
    password: String,
    role: Role,
}

/// An administrator adds an account.
async fn add(
    State(app): State<Shared>,
    Me(me): Me,
    Json(asked): Json<NewAccount>,
) -> Result<Json<Value>, Answer> {
    keeps_passwords(&app)?;
    administrator(&app, &me, ACCOUNTS_ONLY).await?;
    let accounts = &app.service.accounts;
    let person = accounts
        .add_account(&me, &asked.address, &asked.name, &asked.password)
        .await?;
    if asked.role == Role::Administrator {
        accounts.set_administrator(&me, &person, true).await?;
    }
    Ok(Json(json!({ "id": person.as_str() })))
}

#[derive(Deserialize)]
struct NewPassword {
    password: String,
}

/// An administrator gives someone else a new password; everyone signed in as them is signed out.
/// Their own password they change as everyone does, with the current one, so a session taken over
/// can't take the account over.
async fn reset(
    State(app): State<Shared>,
    Me(me): Me,
    Path(who): Path<String>,
    Json(asked): Json<NewPassword>,
) -> Result<Json<Value>, Answer> {
    keeps_passwords(&app)?;
    administrator(&app, &me, ACCOUNTS_ONLY).await?;
    let who = id(&who)?;
    if who == me {
        let refused = Refusal::Refused(
            "Change your own password with your current one (/api/me/password).".to_owned(),
        );
        return Err(ApiError(refused).into());
    }
    // The person's address is kept only as a hash, so the password is judged beside their name.
    app.service
        .accounts
        .set_password(&who, &asked.password, None, None)
        .await?;
    Ok(Json(json!({ "changed": true })))
}

#[derive(Deserialize)]
struct NewRole {
    role: Role,
}

/// An administrator makes someone an administrator, or a member only.
async fn role(
    State(app): State<Shared>,
    Me(me): Me,
    Path(who): Path<String>,
    Json(asked): Json<NewRole>,
) -> Result<Json<Value>, Answer> {
    administrator(&app, &me, ACCOUNTS_ONLY).await?;
    let who = id(&who)?;
    app.service
        .accounts
        .set_administrator(&me, &who, asked.role == Role::Administrator)
        .await?;
    Ok(Json(json!({ "changed": true })))
}

/// An administrator turns someone's account off: its password goes and its sessions end.
async fn turn_off(
    State(app): State<Shared>,
    Me(me): Me,
    Path(who): Path<String>,
) -> Result<Json<Value>, Answer> {
    keeps_passwords(&app)?;
    administrator(&app, &me, ACCOUNTS_ONLY).await?;
    let who = id(&who)?;
    if who == me {
        let refused = Refusal::Refused("You can't turn off your own account.".to_owned());
        return Err(ApiError(refused).into());
    }
    app.service.accounts.turn_off(&who).await?;
    Ok(Json(json!({ "changed": true })))
}

/// The operator's account commands. They act as the server's own account, an administrator, so
/// they make the first administrator on a new server; like the server's other commands, with a
/// local store they need the server stopped. A password is never on the command line, which others
/// on the computer can see: it is typed at the terminal, unseen, or piped in as the first line of
/// standard input.
#[derive(Subcommand)]
pub enum AccountAction {
    /// Adds an account: a new person signing in with this address and the password on standard
    /// input. Starts the directory of a new store.
    Add {
        /// The address the person signs in with.
        address: String,
        /// The person's name, as everyone sees it.
        #[arg(long)]
        name: String,
        /// Administrator or member.
        #[arg(long, value_enum, default_value_t = Role::Member)]
        role: Role,
    },
    /// Gives the account with this address the password on standard input, and signs it out
    /// everywhere.
    Password {
        /// The address the person signs in with.
        address: String,
    },
    /// Makes the account with this address an administrator, or a member only.
    Role {
        /// The address the person signs in with.
        address: String,
        /// Administrator or member.
        #[arg(value_enum)]
        role: Role,
    },
    /// Turns the account with this address off: its password goes and it is signed out everywhere.
    Off {
        /// The address the person signs in with.
        address: String,
    },
    /// Lists everyone: ID, name, role, and whether they have a password here.
    List,
}

/// The password for an account command: typed at the terminal without being shown when standard
/// input is one, or the first line of what is piped in.
///
/// # Errors
///
/// What went wrong reading it, in words.
pub fn password_from_stdin() -> Result<String, String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return rpassword::prompt_password("Password: ")
            .map_err(|e| format!("reading the password: {e}"));
    }
    first_line(&mut stdin.lock())
}

/// The first line of `input`, without its line ending.
fn first_line(input: &mut impl BufRead) -> Result<String, String> {
    let mut line = String::new();
    input
        .read_line(&mut line)
        .map_err(|e| format!("reading the password: {e}"))?;
    let line = line.strip_suffix('\n').unwrap_or(&line);
    Ok(line.strip_suffix('\r').unwrap_or(line).to_owned())
}

/// The person whose account signs in with `address`, or why there's none.
async fn found(app: &Shared, address: &str) -> Result<Id, String> {
    app.service
        .accounts
        .person_of(address)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No account has the address {}.", address.trim()))
}

/// Runs one account command, asking `password` for a password when it needs one
/// ([`password_from_stdin`]).
///
/// # Errors
///
/// What went wrong, in words.
pub async fn command(
    app: &Shared,
    action: AccountAction,
    password: impl FnOnce() -> Result<String, String>,
) -> Result<(), String> {
    let accounts = &app.service.accounts;
    let system = Id::parse(SYSTEM).map_err(|e| e.to_string())?;
    let says = |e: PasswordError| e.to_string();
    let keeps = || {
        keeps_passwords(app).map_err(|_| {
            "This server signs people in through its sign-in provider (the sign_in setting) and \
             keeps no passwords."
                .to_owned()
        })
    };
    match action {
        AccountAction::Add {
            address,
            name,
            role,
        } => {
            keeps()?;
            let password = password()?;
            accounts
                .start_directory()
                .await
                .map_err(|e| e.to_string())?;
            let person = accounts
                .add_account(&system, &address, &name, &password)
                .await
                .map_err(says)?;
            if role == Role::Administrator {
                accounts
                    .set_administrator(&system, &person, true)
                    .await
                    .map_err(says)?;
            }
            println!("added {person}");
        }
        AccountAction::Password { address } => {
            keeps()?;
            let person = found(app, &address).await?;
            let password = password()?;
            accounts
                .set_password(&person, &password, Some(&address), None)
                .await
                .map_err(says)?;
            println!("{person} has a new password");
        }
        AccountAction::Role { address, role } => {
            let person = found(app, &address).await?;
            accounts
                .set_administrator(&system, &person, role == Role::Administrator)
                .await
                .map_err(says)?;
            let role = match role {
                Role::Administrator => "an administrator",
                Role::Member => "a member",
            };
            println!("{person} is {role}");
        }
        AccountAction::Off { address } => {
            keeps()?;
            let person = found(app, &address).await?;
            accounts.turn_off(&person).await.map_err(says)?;
            println!("{person} is turned off");
        }
        AccountAction::List => {
            for account in accounts.accounts().await.map_err(|e| e.to_string())? {
                let role = if account.administrator {
                    "administrator"
                } else {
                    "member"
                };
                let password = if account.password {
                    "password"
                } else {
                    "no password"
                };
                println!("{}\t{}\t{role}\t{password}", account.id, account.name);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_the_first_line_without_its_ending() {
        let read = |text: &str| first_line(&mut text.as_bytes()).unwrap();
        assert_eq!(read("one two \nthree"), "one two ");
        assert_eq!(read("windows\r\nnext"), "windows");
        assert_eq!(read("no ending"), "no ending");
        assert_eq!(read("\n"), "");
        assert_eq!(read(""), "");
        assert_eq!(read("lone\rcarriage\n"), "lone\rcarriage");
    }

    #[test]
    fn a_sign_in_is_its_proxys_last_forwarded_address_only_when_the_proxy_is_trusted() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let forwarded = |values: &[&str]| {
            let mut headers = HeaderMap::new();
            for value in values {
                headers.append("x-forwarded-for", value.parse().unwrap());
            }
            headers
        };
        let trusted = [ip("127.0.0.1")];
        let said = forwarded(&["10.0.0.9, 10.0.0.7"]);
        assert_eq!(client_of(ip("127.0.0.1"), &said, &trusted), ip("10.0.0.7"));
        assert_eq!(
            client_of(ip("::ffff:127.0.0.1"), &said, &trusted),
            ip("10.0.0.7")
        );
        let later = forwarded(&["10.0.0.9", "2001:db8::5"]);
        assert_eq!(
            client_of(ip("127.0.0.1"), &later, &trusted),
            ip("2001:db8::5")
        );
        // Anyone else's header is not believed, and a proxy's that names no address leaves the proxy.
        assert_eq!(client_of(ip("10.0.0.3"), &said, &trusted), ip("10.0.0.3"));
        assert_eq!(client_of(ip("10.0.0.3"), &said, &[]), ip("10.0.0.3"));
        assert_eq!(client_of(ip("127.0.0.1"), &said, &[]), ip("127.0.0.1"));
        for unsaid in [
            forwarded(&[]),
            forwarded(&["unknown"]),
            forwarded(&["10.0.0.9, "]),
        ] {
            assert_eq!(
                client_of(ip("127.0.0.1"), &unsaid, &trusted),
                ip("127.0.0.1")
            );
        }
    }

    #[test]
    fn the_page_says_only_its_own_words_and_loads_nothing() {
        let page = [PAGE_TOP, TOKENS, PAGE_STYLE, PAGE_FORM].concat();
        for outside in [
            "http:", "https:", "//", "src=", "url(", "@import", "<script", "<link",
        ] {
            assert!(!page.contains(outside), "{outside}");
        }
        assert!(PAGE_POLICY.starts_with("default-src 'none';"));
    }
}
