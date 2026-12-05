//! The socket behind the live channel. The rules are in `kit_sync::live` and `Service`; this file
//! only moves messages. Besides the entries of the models a page watches, it says
//! `{"t":"folders"}` when an entry changes what the project's folders hold (a model made, renamed,
//! put in the bin or restored, a package moved), so the page reads them again under its own
//! access, and once more after falling behind.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::Refusal;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::Response;
use construct_api::cloud::spaces::changes_folders;
use futures::{SinkExt, StreamExt};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::StoreError;
use kit_sync::live::{FromBrowser, Watcher, entry_message, reply_message};
use kit_sync::{Orderer, Submit};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use tracing::Instrument;

/// How often a connection re-asks Cedar whether its person may still read what it's watching.
const RECHECK: Duration = Duration::from_secs(15);

pub async fn upgrade(
    State(app): State<Shared>,
    Me(person): Me,
    Path(project): Path<String>,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    // A browser always sends Origin, so this stops another website opening a socket as its visitor.
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin.is_some_and(|o| o != app.settings.public_url()) {
        return Err(ApiError(Refusal::Refused("Wrong site.".to_owned())));
    }
    let project = id(&project)?;
    app.service.may_open_project(&person, &project).await?;
    // The connection's lines carry its upgrade request's ID, which the page is told in the welcome
    // so a report can ask for them (crate::recent).
    let request = headers
        .get(crate::recent::HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let span = tracing::info_span!("live", request = request.as_str(), person = person.as_str());
    Ok(socket.on_upgrade(move |socket| {
        async move {
            let orderer = app.service.orderer(&project).await;
            let live = Live {
                app,
                person,
                project,
                orderer,
                watcher: Watcher::new(),
                request,
            };
            if let Err(e) = live.run(socket).await {
                tracing::debug!("connection closed: {e}");
            }
        }
        .instrument(span)
    }))
}

struct Live {
    app: Shared,
    person: Id,
    project: Id,
    orderer: Arc<Orderer>,
    watcher: Watcher,
    /// The upgrade request's ID.
    request: String,
}

fn gone<E: std::fmt::Display>(e: E) -> StoreError {
    StoreError::Unavailable(e.to_string())
}

/// A connection whose person has lost the project ends there.
fn refused(refusal: Refusal) -> StoreError {
    match refusal {
        Refusal::Failed(e) => e,
        other => StoreError::Unavailable(other.to_string()),
    }
}

/// Milliseconds since the Unix epoch, the clock the orderer stamps entries with.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

impl Live {
    async fn run(mut self, socket: WebSocket) -> Result<(), StoreError> {
        let (mut sink, mut stream) = socket.split();
        let mut bus = self.orderer.subscribe();
        let (reply, mut replies) = mpsc::unbounded_channel();
        let mut recheck = tokio::time::interval(RECHECK);
        loop {
            let mut out: Vec<Value> = Vec::new();
            tokio::select! {
                message = stream.next() => {
                    let Some(message) = message else { return Ok(()) };
                    match message.map_err(gone)? {
                        Message::Text(text) => match serde_json::from_str(&text) {
                            Ok(request) => self.handle(request, &reply, &mut out).await?,
                            Err(e) => out.push(json!({ "t": "error", "reason": e.to_string() })),
                        },
                        Message::Close(_) => return Ok(()),
                        _ => {}
                    }
                }
                entry = bus.recv() => match entry {
                    Ok(entry) => {
                        out.extend(self.watcher.next(&entry));
                        if entry.failed.is_none() && changes_folders(&entry.cmd) {
                            out.push(json!({ "t": "folders" }));
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        self.catch_up(&mut out).await?;
                        out.push(json!({ "t": "folders" }));
                    }
                    Err(RecvError::Closed) => return Ok(()),
                },
                done = replies.recv() => {
                    let Some(done) = done else { return Ok(()) };
                    // By its counter only: a refusal's words may name who holds a claim.
                    if let kit_sync::Reply::Rejected { counter, .. } = &done {
                        tracing::info!(counter, "an edit was turned back");
                    }
                    out.push(reply_message(&done));
                }
                _ = recheck.tick() => self.recheck(&mut out).await?,
            }
            for mut message in out {
                // When this stream wrote the entry, to set against the orderer's stamp and the page's.
                if message.get("t").and_then(Value::as_str) == Some("entry")
                    && let Some(fields) = message.as_object_mut()
                {
                    fields.insert("sent_ms".to_owned(), json!(now_ms()));
                }
                sink.send(Message::Text(message.to_string().into()))
                    .await
                    .map_err(gone)?;
            }
        }
    }

    async fn handle(
        &mut self,
        request: FromBrowser,
        reply: &mpsc::UnboundedSender<kit_sync::Reply>,
        out: &mut Vec<Value>,
    ) -> Result<(), StoreError> {
        match request {
            FromBrowser::Hello {
                client,
                documents,
                since,
            } => {
                let Ok(client) = Id::parse(&client) else {
                    out.push(json!({ "t": "error", "reason": "That isn't a client ID." }));
                    return Ok(());
                };
                let service = &self.app.service;
                let last_counter = service
                    .last_counter(&self.person, &self.project, &client)
                    .await?;
                self.watcher.set_client(client);
                for document in documents {
                    self.watch(&document, out).await?;
                }
                let head = self.head().await?;
                out.push(json!({
                    "t": "welcome",
                    "head": head,
                    "person": self.person.as_str(),
                    "last_counter": last_counter,
                    "request": self.request,
                }));
                self.watcher.set_cursor(head);
                self.send_log(since, head, None, out).await?;
                out.push(json!({ "t": "caught_up", "head": head }));
            }
            FromBrowser::Watch { document, since } => {
                if let Some(document) = self.watch(&document, out).await? {
                    self.send_log(since, self.watcher.cursor(), Some(&document), out)
                        .await?;
                }
            }
            FromBrowser::Stop { document } => {
                if let Ok(document) = Id::parse(&document) {
                    self.watcher.stop(&document);
                }
            }
            FromBrowser::Op {
                counter,
                base,
                document,
                cmd,
                args,
                author_ms,
            } => {
                let (Some(client), Ok(target)) = (self.watcher.client(), Id::parse(&document))
                else {
                    out.push(json!({ "t": "error", "reason": "Say hello first." }));
                    return Ok(());
                };
                let edit = Edit {
                    person: self.person.clone(),
                    client: client.clone(),
                    counter,
                    base,
                    target,
                    cmd,
                    args,
                    author_ms,
                };
                self.orderer
                    .submit(Submit {
                        edit,
                        reply: reply.clone(),
                    })
                    .await?;
            }
        }
        Ok(())
    }

    async fn watch(
        &mut self,
        document: &str,
        out: &mut Vec<Value>,
    ) -> Result<Option<Id>, StoreError> {
        let refused =
            |out: &mut Vec<Value>| out.push(json!({ "t": "refused", "document": document }));
        let Ok(id) = Id::parse(document) else {
            refused(out);
            return Ok(None);
        };
        if self
            .app
            .service
            .may_watch(&self.person, &self.project, &id)
            .await?
        {
            self.watcher.watch(id.clone());
            Ok(Some(id))
        } else {
            refused(out);
            Ok(None)
        }
    }

    async fn head(&self) -> Result<u64, StoreError> {
        self.app
            .service
            .head(&self.person, &self.project)
            .await
            .map_err(refused)
    }

    async fn catch_up(&mut self, out: &mut Vec<Value>) -> Result<(), StoreError> {
        let head = self.head().await?;
        let from = self.watcher.cursor();
        self.watcher.set_cursor(head);
        self.send_log(from, head, None, out).await
    }

    async fn send_log(
        &self,
        from: u64,
        to: u64,
        only: Option<&Id>,
        out: &mut Vec<Value>,
    ) -> Result<(), StoreError> {
        let entries = self
            .app
            .service
            .entries(&self.person, &self.project, from, to)
            .await;
        for entry in entries.map_err(refused)? {
            if self.watcher.sees(&entry) && only.is_none_or(|document| *document == entry.target) {
                out.push(entry_message(&entry));
            }
        }
        Ok(())
    }

    /// Someone taken off a team mid-session stops receiving that team's edits.
    async fn recheck(&mut self, out: &mut Vec<Value>) -> Result<(), StoreError> {
        for document in self.watcher.watched() {
            if !self
                .app
                .service
                .may_watch(&self.person, &self.project, &document)
                .await?
            {
                self.watcher.stop(&document);
                out.push(json!({ "t": "refused", "document": document.as_str() }));
            }
        }
        Ok(())
    }
}
