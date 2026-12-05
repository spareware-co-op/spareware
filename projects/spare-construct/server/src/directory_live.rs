//! The directory's live notice (plan job 26.1): one socket a page, at `/ws/directory`, that says
//! `{"t":"directory"}` whenever an entry applies in the directory's log (a hub, project or team
//! made, renamed, put in the bin or restored, someone put in one, an account changed), so every
//! open page reads its hubs, its hub and its project again, each under its own access, and shows
//! the change at once. The notice says nothing of what changed: what a page may see is what its
//! own reads answer. A page that fell behind is told once, as if one entry had applied.

use crate::http::{ApiError, Me, Shared};
use crate::service::Refusal;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, header};
use axum::response::Response;
use futures::{SinkExt, StreamExt};
use kit_ops::Entry;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;

/// Opens the socket for anyone signed in, from this server's own pages only.
pub async fn upgrade(
    State(app): State<Shared>,
    Me(_): Me,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    // A browser always sends Origin, so this stops another website opening a socket as its visitor.
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin.is_some_and(|o| o != app.settings.public_url()) {
        return Err(ApiError(Refusal::Refused("Wrong site.".to_owned())));
    }
    let entries = app.service.accounts.directory_entries().await;
    Ok(socket.on_upgrade(move |socket| async move {
        if let Err(e) = run(socket, entries).await {
            tracing::debug!("directory notices closed: {e}");
        }
    }))
}

/// Whether the page is told of this: an entry that applied, or entries it may have missed.
fn tells(entry: &Result<Arc<Entry>, RecvError>) -> bool {
    match entry {
        Ok(entry) => entry.failed.is_none(),
        Err(RecvError::Lagged(_)) => true,
        Err(RecvError::Closed) => false,
    }
}

async fn run(socket: WebSocket, mut entries: Receiver<Arc<Entry>>) -> Result<(), axum::Error> {
    let (mut sink, mut stream) = socket.split();
    loop {
        tokio::select! {
            message = stream.next() => match message {
                None | Some(Ok(Message::Close(_))) => return Ok(()),
                Some(Err(e)) => return Err(e),
                Some(Ok(_)) => {}
            },
            entry = entries.recv() => {
                if matches!(entry, Err(RecvError::Closed)) {
                    return Ok(());
                }
                if tells(&entry) {
                    let notice = json!({ "t": "directory" }).to_string();
                    sink.send(Message::Text(notice.into())).await?;
                }
            }
        }
    }
}
