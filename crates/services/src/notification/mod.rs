//! Notification service implementing org.freedesktop.Notifications.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::Context;
use chrono::Utc;
use futures_signals::signal::{Mutable, SignalExt};
use futures_util::StreamExt;
use tracing::{debug, warn};
use zbus::{
    Connection,
    fdo::DBusProxy,
    interface,
    message::Header,
    names::{BusName, UniqueName, WellKnownName},
    object_server::SignalEmitter,
    proxy,
    zvariant::{OwnedValue, Structure},
};

use crate::ServiceStatus;
use crate::applications::icons::{icon_theme_base_dirs, installed_icon, lookup_in};
use crate::core::MutableExt;
use crate::latest::Latest;
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};

const NAME: WellKnownName =
    WellKnownName::from_static_str_unchecked("org.freedesktop.Notifications");
const OBJECT_PATH: &str = "/org/freedesktop/Notifications";
const DEFAULT_TIMEOUT_MS: i32 = 5000;
/// Work that takes longer than this needs a sign that it runs.
const SLOW: Duration = Duration::from_secs(1);
const DEFAULT_ACTION_KEY: &str = "default";
const MAX_NOTIFICATION_HISTORY: usize = 200;

/// Held while claiming or releasing the bus name and object path, so a stop
/// followed quickly by a start cannot interleave and let the stop's late
/// release tear down the new server.
static REGISTRATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The spec's `urgency` hint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

impl Urgency {
    fn from_hint(hint: u8) -> Self {
        match hint {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }
}

/// A single desktop notification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notification {
    pub id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub app_icon_path: Option<PathBuf>,
    pub image_path: Option<PathBuf>,
    pub summary: String,
    pub body: String,
    pub urgency: Urgency,
    pub timeout_ms: i32,
    pub timestamp_ms: i64,
    /// When the popup goes on its own, in unix ms, set only while it is the
    /// top one; `None` keeps it. Moves forward by however long the popups were
    /// held.
    pub expires_at_ms: Option<i64>,
    pub actions: Vec<(String, String)>,
    pub read: bool,
    /// `desktop-entry` hint, without `.desktop`.
    pub desktop_entry: Option<String>,
    /// Pid of the D-Bus client that sent it (the portal's for sandboxed apps).
    pub sender_pid: Option<u32>,
}

impl Notification {
    pub fn has_default_action(&self) -> bool {
        self.actions
            .iter()
            .any(|(key, _)| key == DEFAULT_ACTION_KEY)
    }

    /// App ids or window classes the sender's windows likely carry.
    pub fn app_ids(&self) -> Vec<String> {
        self.desktop_entry
            .iter()
            .chain(Some(&self.app_name).filter(|name| !name.is_empty()))
            .cloned()
            .collect()
    }
}

crate::memory::heap_size!(Urgency);
crate::memory::heap_size!(Notification {
    app_name,
    app_icon,
    app_icon_path,
    image_path,
    summary,
    body,
    actions,
    desktop_entry,
});
crate::memory::heap_size!(NotificationData {
    notifications,
    popup_ids,
});

/// Notification center state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationData {
    /// Shared so a write hands each subscriber pointers, not copies.
    pub notifications: crate::Recent<Arc<Notification>, MAX_NOTIFICATION_HISTORY>,
    pub popup_ids: Vec<u32>,
    /// Set while the pointer holds the popups: their countdowns stand still
    /// at this instant.
    pub popups_held_since_ms: Option<i64>,
    pub dnd: bool,
    pub unread_count: usize,
}

impl NotificationData {
    fn recompute_unread(&mut self) {
        self.unread_count = self.notifications.iter().filter(|n| !n.read).count();
    }

    fn latest_popup(&self) -> Option<Arc<Notification>> {
        let id = self.popup_ids.first().copied()?;
        self.notifications.iter().find(|n| n.id == id).cloned()
    }

    /// Put `notification` on top, replacing any card with its id.
    fn push(&mut self, notification: Notification) {
        let id = notification.id;
        self.popup_ids.retain(|n| *n != id);
        self.notifications
            .push_by(Arc::new(notification), |old, new| old.id == new.id);
        if !self.dnd {
            self.popup_ids.insert(0, id);
        }
        self.recompute_unread();
        self.start_top_countdown();
    }

    /// Only the top popup counts down, so none expires unseen under it. A card
    /// that reaches the top gets its full timeout from then, or from the hold
    /// instant while the popups are held.
    fn start_top_countdown(&mut self) {
        let top = self.popup_ids.first().copied();
        let start = self.popups_held_since_ms.unwrap_or_else(now_ms);
        for item in self.notifications.iter_mut() {
            let expires = (Some(item.id) == top && item.timeout_ms > 0).then(|| {
                item.expires_at_ms
                    .unwrap_or(start + i64::from(item.timeout_ms))
            });
            if item.expires_at_ms != expires {
                Arc::make_mut(item).expires_at_ms = expires;
            }
        }
    }
}

/// A notification the shell posts about itself, one per slot: posting the same
/// slot again replaces its card instead of stacking a second one, so a config
/// error that re-fires on every bad save stays a single card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LocalSlot {
    ConfigError,
    ThemeError,
    ConfigWriteError,
    Battery,
    /// Something the user started did not work, such as a paste.
    ActionFailed,
    /// A screenshot or a recording was saved.
    Captured,
    /// Something runs, see [`NotificationSubscriber::while_slow`].
    Busy,
    /// The time of a focus is over.
    Focus,
}

impl LocalSlot {
    /// The lowest id a slot can have, whatever slots come later.
    const LOWEST: u32 = u32::MAX - u8::MAX as u32;

    /// Slot ids count down from the top of the range and the daemon's count up
    /// from 1, so the two can never meet.
    fn id(self) -> u32 {
        u32::MAX - u32::from(self as u8)
    }

    /// Good news goes on its own. An error the user has not read yet stays: it
    /// is worth more than a tidy popup stack.
    fn urgency_and_timeout(self) -> (Urgency, i32) {
        match self {
            Self::Captured => (Urgency::Normal, DEFAULT_TIMEOUT_MS),
            Self::Busy | Self::Focus => (Urgency::Normal, 0),
            _ => (Urgency::Critical, 0),
        }
    }
}

/// Commands for the notification service.
#[derive(Debug, Clone)]
pub enum NotificationCommand {
    Dismiss(u32),
    DismissLatest,
    DismissAll,
    SetDnd(bool),
    MarkAllRead,
    InvokeAction(u32, String),
    /// A click on the notification: invoke its default action, then dismiss.
    Activate(u32),
    /// Pause popup expiry (pointer over the popups).
    HoldPopups(bool),
}

/// Event-driven notification service.
#[derive(Debug, Clone, Default)]
pub struct NotificationSubscriber {
    core: crate::ServiceCore<NotificationData, NotificationCommand>,
}

impl std::ops::Deref for NotificationSubscriber {
    type Target = crate::ServiceCore<NotificationData, NotificationCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl NotificationSubscriber {
    /// Create the notification subscriber. The D-Bus daemon is claimed by
    /// [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }

    pub fn latest_popup(&self) -> Option<Arc<Notification>> {
        self.data.lock_ref().latest_popup()
    }

    pub fn popup_notifications(&self, limit: usize) -> Vec<Arc<Notification>> {
        let data = self.data.lock_ref();
        data.popup_ids
            .iter()
            .filter_map(|id| data.notifications.iter().find(|n| n.id == *id).cloned())
            .take(limit)
            .collect()
    }

    /// Post a notification from the shell itself. We *are* the notification
    /// daemon, so it goes straight into the state rather than out over D-Bus -
    /// which also means it still shows when the bus name went to someone else
    /// or the service is off. The slot decides how long the popup stays.
    pub fn post_local(&self, slot: LocalSlot, summary: String, body: String) {
        let id = slot.id();
        let (urgency, timeout_ms) = slot.urgency_and_timeout();
        let notification = Notification {
            id,
            app_name: "GPUi Shell".to_string(),
            summary,
            body,
            urgency,
            timeout_ms,
            timestamp_ms: Utc::now().timestamp_millis(),
            ..Notification::default()
        };

        // Do-not-disturb still applies: it lands in the center, unread.
        self.data.lock_mut().push(notification);
        if timeout_ms > 0 {
            let data = self.data.clone();
            tokio::spawn(async move {
                popup_due(&data, id).await;
                deactivate_notification(&data, id);
            });
        }
    }

    /// Run `work`, and show `summary` once it takes longer than a second. The card goes
    /// with the future, so also after a cancel, and leaves no history.
    pub async fn while_slow<T>(&self, summary: &str, work: impl Future<Output = T>) -> T {
        struct Card<'a>(&'a NotificationSubscriber);
        impl Drop for Card<'_> {
            fn drop(&mut self) {
                self.0.clear_local(LocalSlot::Busy);
            }
        }
        let mut work = std::pin::pin!(work);
        if let Ok(done) = tokio::time::timeout(SLOW, &mut work).await {
            return done;
        }
        self.post_local(LocalSlot::Busy, summary.into(), String::new());
        let _card = Card(self);
        work.await
    }

    /// Drop a slot's notification, once whatever it complained about is fixed.
    /// Only that card goes - nothing else can hold a slot id - and when the
    /// slot is empty nothing is touched at all: this runs on every good save,
    /// and every write lock wakes every subscriber.
    pub fn clear_local(&self, slot: LocalSlot) {
        let id = slot.id();
        let posted = self
            .data
            .lock_ref()
            .notifications
            .iter()
            .any(|n| n.id == id);
        if posted {
            remove_notification(&self.data, id);
        }
    }

    /// Apply a command. State-only commands take effect immediately, and so
    /// does everything while the daemon is down - the history is ours either
    /// way. Commands that have to tell a client go through the queue.
    pub fn dispatch(&self, command: NotificationCommand) {
        match command {
            NotificationCommand::SetDnd(enabled) => {
                self.data.update_if_changed(|data| {
                    data.dnd = enabled;
                    if enabled {
                        data.popup_ids.clear();
                    }
                });
            }
            NotificationCommand::MarkAllRead => {
                self.data.update_if_changed(|data| {
                    for item in data.notifications.iter_mut().filter(|n| !n.read) {
                        Arc::make_mut(item).read = true;
                    }
                    data.recompute_unread();
                    data.popup_ids.clear();
                    data.start_top_countdown();
                });
            }
            NotificationCommand::HoldPopups(held) => {
                self.data.update_if_changed(|data| {
                    if data.popups_held_since_ms.is_some() == held {
                        return;
                    }
                    if held {
                        data.popups_held_since_ms = Some(now_ms());
                    } else if let Some(since) = data.popups_held_since_ms.take() {
                        // Deadlines move in the same write that wakes the timers.
                        let shift = now_ms().saturating_sub(since);
                        let popups = data.popup_ids.clone();
                        for item in data.notifications.iter_mut() {
                            if let Some(at) = item.expires_at_ms
                                && popups.contains(&item.id)
                            {
                                Arc::make_mut(item).expires_at_ms = Some(at + shift);
                            }
                        }
                    }
                });
            }
            command if !self.lifecycle.is_up() => {
                for id in self.target_ids(&command) {
                    remove_notification(&self.data, id);
                }
            }
            command => self.jobs.send(command),
        }
    }

    /// The notifications a dismissing command acts on.
    fn target_ids(&self, command: &NotificationCommand) -> Vec<u32> {
        let data = self.data.lock_ref();
        match command {
            NotificationCommand::Dismiss(id)
            | NotificationCommand::InvokeAction(id, _)
            | NotificationCommand::Activate(id) => vec![*id],
            NotificationCommand::DismissLatest => data
                .notifications
                .first()
                .map(|n| n.id)
                .into_iter()
                .collect(),
            NotificationCommand::DismissAll => data.notifications.iter().map(|n| n.id).collect(),
            NotificationCommand::SetDnd(_)
            | NotificationCommand::MarkAllRead
            | NotificationCommand::HoldPopups(_) => Vec::new(),
        }
    }

    async fn execute(&self, command: NotificationCommand) -> anyhow::Result<()> {
        match &command {
            NotificationCommand::InvokeAction(id, action_key) => {
                self.emit_action_invoked(*id, action_key).await;
            }
            NotificationCommand::Activate(id) => {
                let has_default = self
                    .data
                    .lock_ref()
                    .notifications
                    .iter()
                    .any(|n| n.id == *id && n.has_default_action());
                if has_default {
                    self.emit_action_invoked(*id, DEFAULT_ACTION_KEY).await;
                }
            }
            _ => {}
        }
        self.dismiss(self.target_ids(&command), close_on_bus).await;
        Ok(())
    }

    async fn emit_action_invoked(&self, id: u32, action_key: &str) {
        let Ok(conn) = crate::bus::session().await else {
            return;
        };
        if let Ok(iface) = conn
            .object_server()
            .interface::<_, NotificationServer>(OBJECT_PATH)
            .await
        {
            let ctx = iface.signal_emitter();
            let _ = NotificationServer::action_invoked(ctx, id, action_key).await;
        }
    }

    /// `close` tells the sender first: the daemon does not know a removed card.
    async fn dismiss<Fut>(&self, ids: Vec<u32>, close: impl Fn(u32) -> Fut)
    where
        Fut: Future<Output = zbus::Result<()>>,
    {
        for id in ids {
            if self.lifecycle.is_up()
                && let Err(err) = close(id).await
            {
                debug!("Notification {id} closes without its sender: {err}");
            }
            remove_notification(&self.data, id);
        }
    }
}

async fn close_on_bus(id: u32) -> zbus::Result<()> {
    let conn = crate::bus::session().await?;
    let proxy = NotificationsProxy::new(&conn).await?;
    proxy.close_notification(id).await
}

impl ManagedService for NotificationSubscriber {
    fn name(&self) -> &'static str {
        "Notifications"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    fn start(&self) {
        let data = self.data.clone();
        let token = self.begin(self.clone(), |this, command, _| async move {
            this.execute(command).await
        });
        let (pruner, history) = (token.clone(), data.clone());
        tokio::spawn(async move { pruner.run_until_cancelled(prune_image_cache(history)).await });
        token.supervise(self.name(), move |token| register(data.clone(), token));
    }

    /// Releases the bus name as well: a stopped notification daemon must let
    /// another one take over.
    fn stop(&self) {
        self.lifecycle.stop();

        crate::bus::release_bus_name::<NotificationServer>(
            self.lifecycle.clone(),
            NAME,
            OBJECT_PATH,
            &REGISTRATION,
        );
    }
}

/// One attempt: serve the interface, claim the bus name and follow who holds
/// it. Another daemon holding the name is not a failure to retry.
async fn register(data: Mutable<NotificationData>, token: RunToken) -> anyhow::Result<()> {
    let registration = REGISTRATION.lock().await;
    let conn = crate::bus::session()
        .await
        .context("connecting to the session bus")?;

    // A previous run or attempt may still own the object path.
    let _ = conn
        .object_server()
        .remove::<NotificationServer, _>(OBJECT_PATH)
        .await;

    let server = NotificationServer::new(data, conn.clone(), token.clone());
    conn.object_server()
        .at(OBJECT_PATH, server)
        .await
        .context("serving the notification interface")?;

    let (owned, changes) = crate::bus::claim_bus_name(&conn, NAME).await?;
    drop(registration);

    follow_ownership(&token, owned, changes).await
}

/// The bus hands us the name when its owner quits and takes it back when
/// another daemon replaces us, so the status follows it.
async fn follow_ownership(
    token: &RunToken,
    mut owned: bool,
    changes: impl futures_util::Stream<Item = bool>,
) -> anyhow::Result<()> {
    let mut changes = std::pin::pin!(changes);
    loop {
        if owned {
            token.active();
        } else {
            warn!("Bus name '{NAME}' owned by another daemon, notifications unavailable");
            token.set(ServiceStatus::Unavailable);
        }
        owned = changes
            .next()
            .await
            .context("the session bus connection closed")?;
    }
}

#[derive(Debug)]
struct NotificationServer {
    data: Mutable<NotificationData>,
    conn: Connection,
    next_id: u32,
    /// The expiry timer of each notification; a replace renews it, a close
    /// renews and drops it.
    timers: Arc<Mutex<HashMap<u32, Latest>>>,
    /// The run that serves this object: its popup timers end with it.
    token: RunToken,
}

impl NotificationServer {
    fn new(data: Mutable<NotificationData>, conn: Connection, token: RunToken) -> Self {
        let next_id = first_free_id(&data.lock_ref());
        Self {
            data,
            conn,
            next_id,
            timers: Arc::new(Mutex::new(HashMap::new())),
            token,
        }
    }

    async fn sender_pid(&self, sender: &UniqueName<'_>) -> Option<u32> {
        DBusProxy::new(&self.conn)
            .await
            .ok()?
            .get_connection_unix_process_id(BusName::Unique(sender.clone()))
            .await
            .inspect_err(|e| debug!("No pid for notification sender {sender}: {e}"))
            .ok()
    }
}

#[interface(
    name = "org.freedesktop.Notifications",
    proxy(
        gen_blocking = false,
        default_service = "org.freedesktop.Notifications",
        default_path = "/org/freedesktop/Notifications",
    )
)]
impl NotificationServer {
    #[zbus(name = "GetCapabilities")]
    async fn get_capabilities(&self) -> Vec<String> {
        vec![
            "actions".to_string(),
            "body".to_string(),
            "body-markup".to_string(),
            "persistence".to_string(),
        ]
    }

    #[zbus(name = "GetServerInformation")]
    async fn get_server_information(&self) -> (String, String, String, String) {
        (
            "GPUi Shell".to_string(),
            "gpuishell".to_string(),
            "0.1.0".to_string(),
            "1.2".to_string(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[zbus(name = "Notify")]
    async fn notify(
        &mut self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
        #[zbus(header)] header: Header<'_>,
    ) -> u32 {
        let sender_pid = match header.sender() {
            Some(sender) => self.sender_pid(sender).await,
            None => None,
        };

        let id = {
            let existing = self
                .data
                .lock_ref()
                .notifications
                .iter()
                .any(|n| n.id == replaces_id);
            if replaces_id != 0 && existing {
                replaces_id
            } else {
                let id = self.next_id;
                self.next_id = self.next_id.saturating_add(1);
                id
            }
        };

        let urgency = hints
            .get("urgency")
            .and_then(|v| u8::try_from(v.clone()).ok())
            .map_or(Urgency::Normal, Urgency::from_hint);
        let folders = ImageFolders {
            icons: icon_theme_base_dirs(),
            cache: image_cache_dir(),
        };
        let (app_icon_path, image_path) = folders.images(app_icon, &hints, id);
        // The spec: critical notifications don't expire on their own.
        let timeout_ms = if urgency == Urgency::Critical {
            0
        } else if expire_timeout < 0 {
            DEFAULT_TIMEOUT_MS
        } else {
            expire_timeout
        };
        let desktop_entry = hint_string(&hints, &["desktop-entry"])
            .map(|entry| entry.strip_suffix(".desktop").unwrap_or(&entry).to_string());
        let parsed_actions = actions
            .chunks(2)
            .filter_map(|chunk| match chunk {
                [key, label] => Some((key.clone(), label.clone())),
                _ => None,
            })
            .collect();

        let notification = Notification {
            id,
            app_name: app_name.to_string(),
            app_icon: app_icon.to_string(),
            app_icon_path,
            image_path,
            summary: summary.to_string(),
            body: body.to_string(),
            urgency,
            timeout_ms,
            timestamp_ms: now_ms(),
            // Its countdown starts on top of the popups.
            expires_at_ms: None,
            actions: parsed_actions,
            read: false,
            desktop_entry,
            sender_pid,
        };

        self.data.lock_mut().push(notification);

        if timeout_ms > 0 {
            let timer = self
                .timers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(id)
                .or_default()
                .clone();
            let ticket = timer.begin();

            let conn = self.conn.clone();
            let data = self.data.clone();
            let timers = self.timers.clone();
            let token = self.token.clone();
            let countdown = async move {
                // One that is no longer a popup (dismissed, do-not-disturb)
                // still closes for its sender.
                popup_due(&data, id).await;

                if !timer.is_current(ticket) {
                    return;
                }
                timers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id);

                if !deactivate_notification(&data, id) {
                    return;
                }

                // Emit NotificationClosed with reason 1 (expired)
                if let Ok(iface) = conn
                    .object_server()
                    .interface::<_, NotificationServer>(OBJECT_PATH)
                    .await
                {
                    let ctx = iface.signal_emitter();
                    let _ = NotificationServer::notification_closed(ctx, id, 1).await;
                }
            };
            tokio::spawn(async move { token.run_until_cancelled(countdown).await });
        }

        id
    }

    #[zbus(name = "CloseNotification")]
    async fn close_notification(
        &mut self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        if let Some(timer) = self
            .timers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)
        {
            timer.begin();
        }

        if deactivate_notification(&self.data, id) {
            let _ = NotificationServer::notification_closed(&emitter, id, 2).await;
        }
    }

    #[zbus(signal, name = "NotificationClosed")]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal, name = "ActionInvoked")]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

/// The id a new daemon run starts counting from.
///
/// History outlives a restart, and `Notify` replaces any entry with the id
/// it hands out, so counting from 1 again would quietly delete old entries.
/// Local slot ids live at the top of the range and are skipped.
fn first_free_id(data: &NotificationData) -> u32 {
    data.notifications.next_id(|n| {
        if n.id < LocalSlot::LOWEST {
            n.id.into()
        } else {
            0
        }
    }) as u32
}

fn remove_notification(data: &Mutable<NotificationData>, id: u32) -> bool {
    let mut removed = false;
    data.update_if_changed(|state| {
        removed = !state.notifications.remove(|n| n.id == id).is_empty();
        state.popup_ids.retain(|x| *x != id);
        state.recompute_unread();
        state.start_top_countdown();
    });
    removed
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

/// When `id`'s popup is due: `None` once it is no longer a popup, `Some(None)`
/// while it waits under another card or the popups are held.
fn popup_deadline(data: &Mutable<NotificationData>, id: u32) -> Option<Option<i64>> {
    let data = data.lock_ref();
    if !data.popup_ids.contains(&id) {
        return None;
    }
    let deadline = data.notifications.iter().find(|n| n.id == id);
    Some(
        deadline
            .and_then(|n| n.expires_at_ms)
            .filter(|_| data.popups_held_since_ms.is_none()),
    )
}

/// Wait until `id`'s popup is due, or is no longer a popup.
async fn popup_due(data: &Mutable<NotificationData>, id: u32) {
    // Any write may move the deadline: a card above went, the popups were held
    // or let go.
    let mut changes = data.signal_ref(|_| ()).to_stream();
    while let Some(deadline) = popup_deadline(data, id) {
        match deadline.map(|deadline| deadline - now_ms()) {
            Some(remaining) if remaining <= 0 => break,
            Some(remaining) => {
                let due = tokio::time::sleep(Duration::from_millis(remaining as u64));
                tokio::select! {
                    _ = due => {}
                    _ = changes.next() => {}
                }
            }
            None => {
                changes.next().await;
            }
        }
    }
}

fn deactivate_notification(data: &Mutable<NotificationData>, id: u32) -> bool {
    let mut known = false;
    data.update_if_changed(|state| {
        known = state.popup_ids.contains(&id) || state.notifications.iter().any(|n| n.id == id);
        state.popup_ids.retain(|x| *x != id);
        state.start_top_countdown();
    });
    known
}

fn hint_string(hints: &HashMap<String, OwnedValue>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        hints.get(*key).and_then(|v| {
            String::try_from(v.clone())
                .ok()
                .or_else(|| {
                    let raw = format!("{v:?}");
                    raw.strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .map(ToString::to_string)
                })
                .filter(|s| !s.trim().is_empty())
        })
    })
}

fn is_image_source(value: &str) -> bool {
    value.starts_with('/')
        || value.starts_with("file://")
        || value.starts_with("http://")
        || value.starts_with("https://")
}

fn normalize_path(value: &str) -> PathBuf {
    let path = value.strip_prefix("file://").unwrap_or(value);
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications",
    gen_blocking = false
)]
trait Notifications {
    #[zbus(name = "CloseNotification")]
    fn close_notification(&self, id: u32) -> zbus::Result<()>;
}

/// Senders unlink temp images right after `Notify` and `image-data` only
/// lives in the message, so every image is copied here before it is shown.
fn image_cache_dir() -> Option<PathBuf> {
    crate::cache::dir("notifications")
}

/// Hourly, drop the cached images older than a day that no notification in
/// the history still shows.
async fn prune_image_cache(data: Mutable<NotificationData>) {
    let Some(dir) = image_cache_dir() else {
        return;
    };
    let mut hourly = tokio::time::interval(Duration::from_secs(60 * 60));
    loop {
        hourly.tick().await;
        let shown: HashSet<PathBuf> = data
            .lock_ref()
            .notifications
            .iter()
            .flat_map(|n| [n.image_path.clone(), n.app_icon_path.clone()])
            .flatten()
            .collect();
        let dir = dir.clone();
        let _ = tokio::task::spawn_blocking(move || {
            crate::cache::prune(&dir, Duration::from_secs(24 * 60 * 60), |path| {
                shown.contains(path)
            })
        })
        .await;
    }
}

/// Image files a sender may name; anything else (a FIFO, `/dev/zero`, a key
/// file) is never read.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp", "svg"];
const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

struct ImageFolders {
    /// Where [`lookup_icon`](crate::applications::icons::lookup_icon) searches.
    icons: Vec<PathBuf>,
    cache: Option<PathBuf>,
}

impl ImageFolders {
    /// The app icon and the image of a notification.
    ///
    /// Some senders (e.g. Chromium) write the icon/image to a temp file and
    /// unlink it shortly after sending the notification, so only keep paths
    /// that still exist by the time we parse the hints - otherwise gpui's
    /// asset cache logs a load error for a file that's already gone.
    /// Image priority follows the spec: `image-data`, `image-path`, then an
    /// `app_icon` that is a file. A file `app_icon` beside a real image is
    /// the app icon; one that became the image (a screenshot) is not shown
    /// twice.
    fn images(
        &self,
        app_icon: &str,
        hints: &HashMap<String, OwnedValue>,
        id: u32,
    ) -> (Option<PathBuf>, Option<PathBuf>) {
        let app_icon_file = is_image_source(app_icon).then(|| normalize_path(app_icon));
        let hinted_image = self.cache_data(hints, id).or_else(|| {
            hint_string(hints, &["image-path", "image_path"])
                .and_then(|p| self.cache_file(&normalize_path(&p), id))
        });
        let icon_is_image = hinted_image.is_none() && app_icon_file.is_some();
        let image_path = hinted_image.or_else(|| {
            let icon_file = app_icon_file.as_deref()?;
            self.cache_file(icon_file, id)
        });
        let app_icon_path = match &app_icon_file {
            Some(_) if icon_is_image => None,
            Some(file) => Some(file.clone()),
            None => hint_string(hints, &["app_icon", "icon-path", "icon_path"])
                .filter(|value| is_image_source(value))
                .map(|p| normalize_path(&p)),
        }
        .and_then(|p| self.cache_file(&p, id))
        // Fallback: resolve named icon via XDG icon theme lookup
        .or_else(|| self.named_icon(app_icon))
        // Fallback: try desktop-entry hint for icon lookup
        .or_else(|| self.named_icon(&hint_string(hints, &["desktop-entry"])?));
        (app_icon_path, image_path)
    }

    /// The theme icon that a sender names. The lookup also takes a path, which
    /// would show an SVG from any folder.
    fn named_icon(&self, name: &str) -> Option<PathBuf> {
        if name.contains('/') {
            return None;
        }
        lookup_in(&self.icons, name)
            .or_else(|| lookup_in(&self.icons, name.strip_suffix(".desktop")?))
    }

    fn cache_file(&self, source: &Path, id: u32) -> Option<PathBuf> {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;

        let ext = source
            .extension()
            .and_then(|ext| ext.to_str())
            .filter(|ext| IMAGE_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))?;
        // The render of an SVG has no limit, so only an installed icon is one.
        let source = match ext.eq_ignore_ascii_case("svg") {
            true => installed_icon(&self.icons, source)?,
            false => source.to_path_buf(),
        };
        // O_NONBLOCK: a FIFO swapped in after the name check cannot block the open.
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(0o4000)
            .open(source)
            .ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_IMAGE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            return None;
        }
        self.write(id, ext, &bytes)
    }

    fn cache_data(&self, hints: &HashMap<String, OwnedValue>, id: u32) -> Option<PathBuf> {
        self.write(id, "png", &image_data_png(hints)?)
    }

    fn write(&self, id: u32, ext: &str, bytes: &[u8]) -> Option<PathBuf> {
        crate::cache::store_image(self.cache.as_deref()?, id.into(), ext, bytes).ok()
    }
}

/// `image-data` (`iibiiay`): width, height, row stride, has alpha, bits per
/// sample, channels, pixels. Encoded as a PNG.
fn image_data_png(hints: &HashMap<String, OwnedValue>) -> Option<Vec<u8>> {
    let value = ["image-data", "image_data", "icon_data"]
        .iter()
        .find_map(|key| hints.get(*key))?;
    let structure = Structure::try_from(value.clone()).ok()?;
    let fields = structure.fields();
    if fields.len() != 7 {
        return None;
    }
    let width = i32::try_from(&fields[0]).ok()?;
    let height = i32::try_from(&fields[1]).ok()?;
    let stride = i32::try_from(&fields[2]).ok()?;
    let has_alpha = bool::try_from(&fields[3]).ok()?;
    let bits = i32::try_from(&fields[4]).ok()?;
    let channels = i32::try_from(&fields[5]).ok()?;
    let data = Vec::<u8>::try_from(fields[6].clone()).ok()?;
    if bits != 8 || width <= 0 || height <= 0 || channels < 3 || (has_alpha && channels < 4) {
        return None;
    }
    let (width, height, stride, channels) = (
        width as usize,
        height as usize,
        stride as usize,
        channels as usize,
    );
    let mut rgba = image::RgbaImage::new(width as u32, height as u32);
    for y in 0..height {
        for x in 0..width {
            let start = y * stride + x * channels;
            let px = data.get(start..start + channels)?;
            let alpha = if has_alpha { px[3] } else { 255 };
            rgba.put_pixel(
                x as u32,
                y as u32,
                image::Rgba([px[0], px[1], px[2], alpha]),
            );
        }
    }
    let mut png = Vec::new();
    rgba.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A config error has to reach the center as one sticky card, and the next
    /// one about the same file must replace it rather than stack - a bad file
    /// gets saved repeatedly while it is being fixed.
    #[test]
    fn a_local_slot_holds_a_single_sticky_notification() {
        let notifications = NotificationSubscriber::new();

        notifications.post_local(LocalSlot::ConfigError, "first".into(), "body".into());
        notifications.post_local(LocalSlot::ConfigError, "second".into(), "body".into());

        let data = notifications.get();
        assert_eq!(data.notifications.len(), 1);
        assert_eq!(data.notifications[0].summary, "second");
        assert_eq!(data.unread_count, 1);
        // Never expires on its own, and sits above the daemon's ids.
        assert_eq!(data.notifications[0].timeout_ms, 0);
        assert_eq!(data.popup_ids, vec![u32::MAX]);

        notifications.clear_local(LocalSlot::ConfigError);
        assert!(notifications.get().notifications.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn slow_work_has_a_card_until_it_ends() {
        let notifications = NotificationSubscriber::new();
        let cards = || {
            let data = notifications.get();
            (data.notifications.len(), data.popup_ids.len())
        };
        let work = |seconds, result: Result<(), ()>| {
            let notifications = notifications.clone();
            tokio::spawn(async move {
                let work = async {
                    tokio::time::sleep(Duration::from_secs(seconds)).await;
                    result
                };
                notifications.while_slow("Reading", work).await
            })
        };
        let after = |millis| tokio::time::sleep(Duration::from_millis(millis));

        for result in [Ok(()), Err(())] {
            let slow = work(10, result);
            after(900).await;
            assert_eq!(cards(), (0, 0), "too early");
            after(200).await;
            assert_eq!(cards(), (1, 1));
            assert_eq!(slow.await.unwrap(), result);
            assert_eq!(cards(), (0, 0), "after {result:?}");
        }

        let cancelled = work(10, Ok(()));
        after(1100).await;
        assert_eq!(cards(), (1, 1));
        cancelled.abort();
        assert!(cancelled.await.unwrap_err().is_cancelled());
        assert_eq!(cards(), (0, 0), "after a cancel");
    }

    /// A saved screenshot is a short message. A second one starts it again.
    #[tokio::test]
    async fn a_screenshot_popup_goes_on_its_own() {
        let notifications = NotificationSubscriber::new();
        let post = |name: &str| {
            notifications.post_local(LocalSlot::Captured, "Saved".into(), name.into());
        };
        post("first");
        post("second");
        let card = notifications.latest_popup().expect("a popup");
        assert_eq!(
            (card.body.as_str(), card.urgency),
            ("second", Urgency::Normal)
        );
        assert_eq!(card.timeout_ms, DEFAULT_TIMEOUT_MS);

        // Its time passes.
        for item in notifications.data.lock_mut().notifications.iter_mut() {
            Arc::make_mut(item).expires_at_ms = Some(now_ms());
        }
        tokio::time::timeout(Duration::from_secs(10), async {
            while notifications.latest_popup().is_some() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the popup goes");
        assert_eq!(
            notifications.get().notifications.len(),
            1,
            "one card stays in the center"
        );
    }

    /// The user reads them in the center, so none may pop up again after it.
    #[test]
    fn marking_all_read_empties_the_popup_queue() {
        let notifications = NotificationSubscriber::new();
        notifications.post_local(LocalSlot::ConfigError, "critical".into(), String::new());
        notifications.data.lock_mut().push(Notification {
            id: 7,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            ..Notification::default()
        });
        assert_eq!(notifications.popup_notifications(9).len(), 2);

        notifications.dispatch(NotificationCommand::MarkAllRead);

        let data = notifications.get();
        assert!(data.popup_ids.is_empty());
        assert_eq!((data.notifications.len(), data.unread_count), (2, 0));
        assert!(data.notifications.iter().all(|n| n.expires_at_ms.is_none()));
    }

    /// A file that parses again clears its own card and nothing else: neither
    /// the other file's, nor anything that came in over the bus.
    #[test]
    fn clearing_a_slot_leaves_every_other_notification_alone() {
        let notifications = NotificationSubscriber::new();
        notifications.post_local(LocalSlot::ConfigError, "config".into(), String::new());
        notifications.post_local(LocalSlot::ThemeError, "theme".into(), String::new());
        notifications
            .data
            .lock_mut()
            .notifications
            .push(Arc::new(Notification {
                id: 7,
                summary: "from an app on the bus".to_string(),
                ..Notification::default()
            }));

        notifications.clear_local(LocalSlot::ConfigError);
        // The second call has nothing left to do, and must not take the
        // neighbours with it.
        notifications.clear_local(LocalSlot::ConfigError);

        let surviving: Vec<u32> = notifications
            .get()
            .notifications
            .iter()
            .map(|n| n.id)
            .collect();
        assert_eq!(surviving, vec![7, LocalSlot::ThemeError.id()]);
    }

    #[test]
    fn plain_path_unchanged() {
        assert_eq!(
            normalize_path("/home/user/pic.png"),
            PathBuf::from("/home/user/pic.png")
        );
    }

    #[test]
    fn strips_file_scheme() {
        assert_eq!(
            normalize_path("file:///home/user/pic.png"),
            PathBuf::from("/home/user/pic.png")
        );
    }

    #[test]
    fn decodes_percent_space() {
        assert_eq!(
            normalize_path("file:///home/user/My%20Pictures/test.png"),
            PathBuf::from("/home/user/My Pictures/test.png"),
        );
    }

    #[test]
    fn decodes_utf8_sequence() {
        assert_eq!(
            normalize_path("/tmp/%C3%A9.png"),
            PathBuf::from("/tmp/é.png")
        );
    }

    #[test]
    fn decodes_lowercase_hex() {
        assert_eq!(normalize_path("/a/b%2fc"), PathBuf::from("/a/b/c"));
    }

    #[test]
    fn keeps_invalid_hex_literal() {
        assert_eq!(normalize_path("/a/%ZZ/b"), PathBuf::from("/a/%ZZ/b"));
    }

    #[test]
    fn keeps_trailing_short_percent() {
        assert_eq!(normalize_path("/a/%2"), PathBuf::from("/a/%2"));
        assert_eq!(normalize_path("/a/%"), PathBuf::from("/a/%"));
    }

    #[test]
    fn mixed_encoding() {
        assert_eq!(
            normalize_path("file:///tmp/My%20%C3%A9.png"),
            PathBuf::from("/tmp/My é.png"),
        );
    }

    #[test]
    fn a_sender_shows_an_svg_of_an_installed_icon_only() {
        let root = std::env::temp_dir().join(format!("gpuishell-notify-{}", std::process::id()));
        let apps = root.join("icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&apps).unwrap();
        let folders = ImageFolders {
            icons: vec![root.join("icons")],
            cache: Some(root.join("cache")),
        };
        let file = |path: PathBuf| {
            std::fs::write(&path, path.to_str().unwrap()).unwrap();
            path.to_str().unwrap().to_owned()
        };
        let (svg, png) = (file(root.join("x.svg")), file(root.join("x.png")));
        let installed = file(apps.join("org.mozilla.firefox.svg"));
        let link = apps.join("link.svg");
        std::os::unix::fs::symlink(&svg, &link).unwrap();
        let link = link.to_str().unwrap();

        let images = |app_icon: &str, hint: Option<(&str, &str)>| {
            let hints = hint.map(|(key, value)| {
                let value = zbus::zvariant::Value::from(value).try_into().unwrap();
                (key.to_string(), value)
            });
            folders.images(app_icon, &hints.into_iter().collect(), 1)
        };
        let source = |path: Option<PathBuf>| std::fs::read_to_string(path?).ok();

        for path in [&svg, link, &format!("file://{svg}")] {
            assert_eq!(images(path, None), (None, None), "{path}");
            let hint = Some(("image-path", path));
            assert_eq!(images("", hint), (None, None), "{path}");
        }
        for path in [&installed, &png, &format!("file://{png}")] {
            let shown = path.strip_prefix("file://").unwrap_or(path);
            let (icon, image) = images(path, None);
            assert!(icon.is_none() && image.as_ref().unwrap().starts_with(root.join("cache")));
            assert_eq!(source(image).as_deref(), Some(shown));
        }

        for name in ["org.mozilla.firefox", "org.mozilla.firefox.desktop"] {
            let (icon, _) = images("", Some(("desktop-entry", name)));
            assert_eq!(source(icon), Some(installed.clone()), "{name}");
        }
        let without_extension = svg.strip_suffix(".svg").unwrap();
        for path in [&svg, without_extension, &format!("{svg}.desktop")] {
            let hint = Some(("desktop-entry", path));
            assert_eq!(images("", hint), (None, None), "{path}");
        }
        assert!(apps.join("../../../../x.svg").exists());
        assert_eq!(images("../../../../x", None), (None, None));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A restarted daemon must not hand out ids still in the history: `Notify`
    /// replaces whatever holds the id, which deleted old entries.
    #[test]
    fn a_restart_keeps_counting_past_the_history() {
        let notifications = NotificationSubscriber::new();
        assert_eq!(first_free_id(&notifications.get()), 1);

        for slot in [LocalSlot::ConfigError, LocalSlot::ActionFailed] {
            notifications.post_local(slot, "bad".into(), String::new());
        }
        {
            let mut data = notifications.data.lock_mut();
            for id in [3, 7] {
                data.notifications.push(Arc::new(Notification {
                    id,
                    ..Notification::default()
                }));
            }
        }
        assert_eq!(first_free_id(&notifications.get()), 8);
    }

    #[tokio::test]
    async fn a_dismiss_removes_the_cards_while_the_bus_is_down() {
        let notifications = NotificationSubscriber::new();
        let _run = notifications.lifecycle.begin();
        for id in 1..=3 {
            notifications.data.lock_mut().push(Notification {
                id,
                ..Notification::default()
            });
        }
        let bus_down = async |_| Err(zbus::Error::InvalidReply);

        let one = notifications.target_ids(&NotificationCommand::Dismiss(2));
        notifications.dismiss(one, bus_down).await;
        let left: Vec<u32> = notifications
            .get()
            .notifications
            .iter()
            .map(|n| n.id)
            .collect();
        assert_eq!(left, [3, 1]);

        let all = notifications.target_ids(&NotificationCommand::DismissAll);
        notifications.dismiss(all, bus_down).await;
        assert!(notifications.get().notifications.is_empty());
    }

    #[tokio::test]
    async fn the_status_follows_the_bus_name() {
        use futures_signals::signal::SignalExt;

        let lifecycle = Lifecycle::default();
        let token = lifecycle.begin();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let changes = futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx));
        let follow = tokio::spawn(async move { follow_ownership(&token, false, changes).await });
        let reaches = |status| {
            tokio::time::timeout(
                Duration::from_secs(1),
                lifecycle.status_signal().wait_for(status),
            )
        };

        // Queued behind mako.
        reaches(ServiceStatus::Unavailable).await.unwrap();
        // Mako quits and the bus hands the name over.
        tx.send(true).unwrap();
        reaches(ServiceStatus::Active).await.unwrap();
        // Another daemon replaces the shell.
        tx.send(false).unwrap();
        reaches(ServiceStatus::Unavailable).await.unwrap();
        // A closed connection is a failure for the supervisor to retry.
        drop(tx);
        assert!(follow.await.unwrap().is_err());
    }

    /// In a burst only the top card counts down; the next one gets its full
    /// timeout once it reaches the top, so none expires unseen.
    #[test]
    fn only_the_top_popup_counts_down() {
        let notifications = NotificationSubscriber::new();
        let data = &notifications.data;
        let card = |id| Notification {
            id,
            timeout_ms: 5000,
            ..Notification::default()
        };
        for id in 1..=3 {
            data.lock_mut().push(card(id));
        }
        assert!(matches!(popup_deadline(data, 3), Some(Some(_))));
        assert_eq!(popup_deadline(data, 2), Some(None));
        assert_eq!(popup_deadline(data, 1), Some(None));

        let before = now_ms();
        deactivate_notification(data, 3);
        assert!(matches!(popup_deadline(data, 2), Some(Some(at)) if at >= before + 5000));
        assert_eq!(popup_deadline(data, 1), Some(None));

        // Held, the card that reaches the top starts at the hold instant.
        notifications.dispatch(NotificationCommand::HoldPopups(true));
        let since = notifications.get().popups_held_since_ms.unwrap();
        remove_notification(data, 2);
        assert_eq!(popup_deadline(data, 1), Some(None));
        let expires = |id| {
            data.lock_ref()
                .notifications
                .iter()
                .find(|n| n.id == id)?
                .expires_at_ms
        };
        assert_eq!(expires(1), Some(since + 5000));
        notifications.dispatch(NotificationCommand::HoldPopups(false));
        assert!(matches!(popup_deadline(data, 1), Some(Some(at)) if at >= since + 5000));
    }
}
