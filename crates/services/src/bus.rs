//! Shared D-Bus connections.
//!
//! All services share one system-bus and one session-bus connection. The
//! connections are built with zbus's internal executor disabled and are driven
//! by a task on the shared tokio runtime instead — zbus otherwise spawns one
//! dedicated OS thread per connection to tick its executor.

use anyhow::Context;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use tokio::sync::OnceCell;
use zbus::fdo::{DBusProxy, RequestNameFlags, RequestNameReply};
use zbus::names::WellKnownName;
use zbus::{Connection, connection::Builder};

static SYSTEM: OnceCell<Connection> = OnceCell::const_new();
static SESSION: OnceCell<Connection> = OnceCell::const_new();

/// Get the shared system-bus connection, creating it on first use.
pub async fn system() -> zbus::Result<Connection> {
    SYSTEM
        .get_or_try_init(|| build(Builder::system()))
        .await
        .cloned()
}

/// Get the shared session-bus connection, creating it on first use.
pub async fn session() -> zbus::Result<Connection> {
    SESSION
        .get_or_try_init(|| build(Builder::session()))
        .await
        .cloned()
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
    serialize: &'static tokio::sync::Mutex<()>,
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
