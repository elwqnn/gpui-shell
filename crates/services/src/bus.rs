//! Shared D-Bus connections.
//!
//! All services share one system-bus and one session-bus connection. The
//! connections are built with zbus's internal executor disabled and are driven
//! by a task on the shared tokio runtime instead — zbus otherwise spawns one
//! dedicated OS thread per connection to tick its executor.
//!
//! A connection does not come back after its bus goes away, so the next caller
//! gets a new one: a listener that fails recovers with its next attempt.

use anyhow::Context;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use tokio::sync::Mutex;
use zbus::fdo::{DBusProxy, RequestNameFlags, RequestNameReply};
use zbus::names::WellKnownName;
use zbus::{Connection, connection::Builder};

static SYSTEM: Mutex<Option<Connection>> = Mutex::const_new(None);
static SESSION: Mutex<Option<Connection>> = Mutex::const_new(None);

/// Get the shared system-bus connection, opening it when there is none or it closed.
pub async fn system() -> zbus::Result<Connection> {
    shared(&SYSTEM, || build(Builder::system())).await
}

/// Get the shared session-bus connection, opening it when there is none or it closed.
pub async fn session() -> zbus::Result<Connection> {
    shared(&SESSION, || build(Builder::session())).await
}

/// The connection in `slot` while it is open, else a new one from `open`.
async fn shared<Fut>(
    slot: &Mutex<Option<Connection>>,
    open: impl FnOnce() -> Fut,
) -> zbus::Result<Connection>
where
    Fut: Future<Output = zbus::Result<Connection>>,
{
    let mut slot = slot.lock().await;
    if let Some(conn) = slot.as_ref().filter(|conn| !conn.is_closed()) {
        return Ok(conn.clone());
    }
    Ok(slot.insert(open().await?).clone())
}

async fn build(builder: zbus::Result<Builder<'static>>) -> zbus::Result<Connection> {
    let conn = builder?.internal_executor(false).build().await?;
    let executor = conn.executor().clone();
    tokio::spawn(async move {
        loop {
            executor.tick().await;
        }
    });
    Ok(conn)
}

/// Ask for `name`, letting a later daemon replace us. Returns whether we hold
/// it now and every later change of hands (`true` = acquired), subscribed
/// before the request so none slips between.
pub(crate) async fn claim_bus_name(
    conn: &Connection,
    name: WellKnownName<'static>,
) -> anyhow::Result<(bool, BoxStream<'static, bool>)> {
    let dbus = DBusProxy::new(conn).await?;
    let filter = [(0, name.as_str())];
    let acquired = dbus.receive_name_acquired_with_args(&filter).await?;
    let lost = dbus.receive_name_lost_with_args(&filter).await?;
    let reply = dbus
        .request_name(name.clone(), RequestNameFlags::AllowReplacement.into())
        .await
        .with_context(|| format!("requesting the bus name '{name}'"))?;
    let changes = futures_util::stream::select(acquired.map(|_| true), lost.map(|_| false));
    Ok((reply != RequestNameReply::InQueue, changes.boxed()))
}

/// Drop the object `I` at `path` and give `name` up if the service is still
/// stopped, so another daemon can take over; `serialize` orders it against
/// the service's own claim.
pub(crate) fn release_bus_name<I: zbus::object_server::Interface>(
    lifecycle: crate::Lifecycle,
    name: WellKnownName<'static>,
    path: &'static str,
    serialize: &'static Mutex<()>,
) {
    tokio::spawn(async move {
        let _claim = serialize.lock().await;
        // Started again before this ran: the new run owns the name now.
        if !lifecycle.is_stopped() {
            return;
        }
        let Ok(conn) = session().await else {
            return;
        };
        let _ = conn.object_server().remove::<I, _>(path).await;
        if let Ok(dbus) = DBusProxy::new(&conn).await {
            let _ = dbus.release_name(name).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    /// A connection to a peer that is no bus, and its other end.
    async fn pair() -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().expect("socket pair");
        let client = Builder::async_io_unix_stream(ours).p2p();
        let server = Builder::async_io_unix_stream(theirs)
            .server(zbus::Guid::generate())
            .map(Builder::p2p);
        let (client, server) = tokio::join!(build(Ok(client)), build(server));
        (client.expect("client"), server.expect("server"))
    }

    #[tokio::test]
    async fn a_closed_connection_is_replaced_and_an_open_one_is_kept() {
        let slot = Mutex::new(None);
        let (first, peer) = pair().await;
        let (second, _peer) = pair().await;

        let opened = shared(&slot, async || Ok(first.clone())).await.unwrap();
        assert_eq!(opened.server_guid(), first.server_guid());
        let kept = shared(&slot, async || Ok(second.clone())).await.unwrap();
        assert_eq!(kept.server_guid(), first.server_guid());

        peer.close().await.expect("close the peer");
        first.closed().await;
        shared(&slot, async || Err(zbus::Error::InvalidReply))
            .await
            .expect_err("the bus is still down");
        let replaced = shared(&slot, async || Ok(second.clone())).await.unwrap();
        assert_eq!(replaced.server_guid(), second.server_guid());
    }
}
