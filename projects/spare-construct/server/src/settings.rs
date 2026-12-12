//! Settings. Moving from one free server to three paid ones changes these and no code:
//! `STACK_PD` lists three addresses, and `STACK_FILES_URL` names S3 or Google Cloud Storage. Moving
//! to one computer with no store cluster is `STACK_LOCAL_STORE`, a file to keep everything in, and
//! to an office's network with no internet `STACK_SIGN_IN=password` as well, accounts kept here.

use crate::geometry::Builder;
use crate::local_accounts::SignIn;
use crate::report::tracker::TrackerSettings;
use clap::Args;
use std::net::IpAddr;
use std::path::PathBuf;

/// The address people type when [`Settings::public_url`] isn't named: this computer's own server.
pub const LOCAL_URL: &str = "http://localhost:8080";

/// The server's settings, from its command line or its environment.
#[derive(Args, Clone, Debug)]
pub struct Settings {
    /// Where this server listens.
    #[arg(long, env = "STACK_BIND", default_value = "127.0.0.1:8080")]
    pub bind: String,
    /// The address people type, used for the sign-in return and the https-only cookie, and the one
    /// site whose pages may sign in, sign out or change an account here (`crate::http::from_here`).
    /// Unset, the first two are [`LOCAL_URL`], and such a request is let through when its page is
    /// this server as the browser reached it. Read it through [`Settings::public_url`].
    #[arg(long, env = "STACK_PUBLIC_URL")]
    pub public_url: Option<String>,
    /// The proxies in front of this server whose `X-Forwarded-For` says which computer a sign-in
    /// came from: the shipped layout's own Caddy, on this computer, unless named. A request from any
    /// other address is that address's, whatever it says (`crate::local_accounts::client_of`).
    #[arg(
        long,
        env = "STACK_TRUSTED_PROXIES",
        default_value = "127.0.0.1",
        value_delimiter = ','
    )]
    pub trusted_proxies: Vec<IpAddr>,
    /// PD addresses, comma separated. One on the free server, three in production.
    #[arg(
        long,
        env = "STACK_PD",
        default_value = "127.0.0.1:2379",
        value_delimiter = ','
    )]
    pub pd: Vec<String>,
    /// A file on this computer to keep everything in, files included, in place of the shared
    /// store: for one person on one computer, or an office with no internet (`crate::store`).
    /// Unset, as it is unless named, the server uses the shared store at `pd` with its files at
    /// `files_url`; set, those two are not used.
    #[arg(long, env = "STACK_LOCAL_STORE")]
    pub local_store: Option<PathBuf>,
    /// Where files go: `s3://bucket`, `gs://bucket` or `file:///path`.
    #[arg(long, env = "STACK_FILES_URL", default_value = "s3://spare-files")]
    pub files_url: String,
    /// Where backups go, best somewhere other than this server.
    #[arg(long, env = "STACK_BACKUP_URL", default_value = "s3://spare-backups")]
    pub backup_url: String,
    /// How people sign in: `openid`, through the OpenID Connect provider below, or `password`, with
    /// the accounts this server keeps itself and no outside sign-in, for an office with no internet
    /// (`crate::local_accounts`).
    #[arg(long, env = "STACK_SIGN_IN", value_enum, default_value_t = SignIn::Openid)]
    pub sign_in: SignIn,
    /// The OpenID Connect sign-in provider.
    #[arg(
        long,
        env = "OIDC_ISSUER",
        default_value = "https://accounts.google.com"
    )]
    pub oidc_issuer: String,
    /// This server's client ID at the sign-in provider.
    #[arg(long, env = "OIDC_CLIENT_ID", default_value = "")]
    pub oidc_client_id: String,
    /// This server's client secret at the sign-in provider.
    #[arg(long, env = "OIDC_CLIENT_SECRET", default_value = "")]
    pub oidc_client_secret: String,
    /// Maps people to the addresses that sign in as them: anna=someone@gmail.com,dan=...
    #[arg(long, env = "STACK_PEOPLE", default_value = "")]
    pub people: String,
    /// How often a server looks for edits another server ordered, in milliseconds.
    #[arg(long, env = "STACK_TAIL_MS", default_value_t = 30)]
    pub tail_ms: u64,
    /// How long an automatic claim lasts after the last edit, in milliseconds.
    #[arg(long, env = "STACK_CLAIM_MS", default_value_t = 30_000)]
    pub claim_ms: u64,
    /// What builds shapes: `stand-in`, as the browser does, or `kernel`, which needs a server
    /// built with the `kernel` feature.
    #[arg(long, env = "STACK_GEOMETRY", value_enum, default_value_t = Builder::StandIn)]
    pub geometry: Builder,
    /// Where the kernel's geometry for the browser is, which a server built with the `kernel`
    /// feature serves to the page for a document on the kernel's edition.
    /// `scripts/build-shapes-kernel.sh` builds it into `app/pkg-kernel`, the default; it isn't
    /// committed, being far larger than the stand-in's (note CON-A3-F1-P1-kernel-in-the-browser).
    #[arg(
        long,
        env = "STACK_SHAPES_KERNEL",
        default_value = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/pkg-kernel")
    )]
    pub shapes_kernel: PathBuf,
    /// The co-op's private issue tracker, which every report received is opened in (piece A152,
    /// `crate::report::tracker`): all three of its settings, or none.
    #[command(flatten)]
    pub tracker: TrackerSettings,
}

impl Settings {
    /// The address people type: the one named, or [`LOCAL_URL`].
    #[must_use]
    pub fn public_url(&self) -> &str {
        self.public_url.as_deref().unwrap_or(LOCAL_URL)
    }
}
