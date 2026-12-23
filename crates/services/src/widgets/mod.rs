//! Widgets service: the Svelte cards of the launcher. One node process mounts
//! them while they show, and prints batches of element operations. All that it
//! prints is untrusted.

mod style;
mod tree;

use std::collections::{BTreeMap, HashMap};
use std::fs::OpenOptions;
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{broadcast, watch};
use tokio::time::{Instant, sleep_until};

pub use style::*;
pub use tree::{Element, Kind};

use crate::core::MutableExt;
use crate::extensions::shown;
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};
use crate::{cache, process};
use tree::Tree;

/// The host stays this long after the cards close, for a fast next open.
const LINGER: Duration = Duration::from_secs(5);
const MAX_LINE: usize = 1 << 20;
const MAX_ERROR: usize = 300;
const LOG: &str = "host.log";

const NODE_ARGS: &[&str] = &[
    "--max-semi-space-size=1",
    "--optimize-for-size",
    "--conditions",
    "custom-renderer",
    "--conditions",
    "development",
    "--import",
    "gpuix-svelte/register",
    "--input-type=module",
    "-e",
    include_str!("host.mjs"),
];

/// The cards to show, in this order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Show {
    pub widgets: Vec<Widget>,
    /// CSS variables, without the `--`.
    pub theme: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widget {
    pub id: String,
    pub file: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WidgetsState {
    pub cards: Vec<Card>,
}

/// With no view and no error, the card loads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub id: String,
    /// The last one stays after the host ends.
    pub view: Option<Arc<Element>>,
    pub error: Option<String>,
}

crate::memory::heap_size!(WidgetsState { cards });
crate::memory::heap_size!(Card { id, view, error });

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetsCommand {
    /// Click the element with this [`Element::id`].
    Click(u64),
}

/// How to start the host, apart from the service for the tests.
#[derive(Debug)]
struct Program {
    program: &'static str,
    args: Vec<String>,
    /// The runtime folder, where the user installs gpuix-svelte.
    dir: Option<PathBuf>,
    log: Option<PathBuf>,
    linger: Duration,
}

#[derive(Debug, Clone)]
pub struct WidgetsSubscriber {
    core: crate::ServiceCore<WidgetsState, WidgetsCommand>,
    program: Arc<Program>,
    shown: watch::Sender<Option<Show>>,
    /// Only a running host listens.
    clicks: broadcast::Sender<u64>,
    hosts: Arc<AtomicU32>,
}

impl std::ops::Deref for WidgetsSubscriber {
    type Target = crate::ServiceCore<WidgetsState, WidgetsCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl Default for WidgetsSubscriber {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    Batch(Vec<Value>),
    Card { id: String, node: u32 },
    Error { id: String, message: String },
}

impl WidgetsSubscriber {
    pub fn new() -> Self {
        Self::with(Program {
            program: "node",
            args: NODE_ARGS.iter().map(ToString::to_string).collect(),
            dir: runtime_dir(),
            log: cache::dir("widgets"),
            linger: LINGER,
        })
    }

    fn with(program: Program) -> Self {
        Self {
            core: Default::default(),
            program: Arc::new(program),
            shown: watch::Sender::new(None),
            clicks: broadcast::Sender::new(16),
            hosts: Default::default(),
        }
    }

    /// Show these cards, or none after the launcher closes. A repeat tries a
    /// host that could not start again.
    pub fn show(&self, show: Option<Show>) {
        self.shown.send_replace(show);
    }

    async fn execute(self, command: WidgetsCommand, _: RunToken) -> Result<()> {
        let WidgetsCommand::Click(element) = command;
        // An error is no host.
        let _ = self.clicks.send(element);
        Ok(())
    }

    async fn run(self, token: RunToken) -> Result<()> {
        let mut shown = self.shown.subscribe();
        token.active();
        loop {
            let Some(show) = shown.wait_for(Option::is_some).await?.clone() else {
                continue;
            };
            self.set_cards(&show, &token);
            match self.start_host() {
                Ok(host) => {
                    if let Err(message) = self.drive(host, show, &mut shown, &token).await {
                        self.fail(&message, &token);
                        anyhow::bail!(message);
                    }
                }
                Err(message) => {
                    self.fail(&message, &token);
                    shown.changed().await?;
                }
            }
        }
    }

    /// The error is a text for the user.
    fn start_host(&self) -> Result<process::Host, String> {
        let Program { dir, log, .. } = &*self.program;
        let (Some(dir), Some(log)) = (dir, log) else {
            return Err("There is no home folder".into());
        };
        if !dir.join("node_modules/gpuix-svelte").is_dir() {
            return Err(format!("Install gpuix-svelte in {}", dir.display()));
        }
        let log = cache::write_private(log, LOG, b"")
            .and_then(|path| OpenOptions::new().append(true).open(path))
            .map_err(|err| format!("{}: {err}", log.join(LOG).display()))?;
        let mut command = Command::new(self.program.program);
        command.args(&self.program.args).current_dir(dir);
        process::host(command, log).map_err(|err: io::Error| match err.kind() {
            ErrorKind::NotFound => format!("{} is not installed", self.program.program),
            _ => format!("{} did not start: {err}", self.program.program),
        })
    }

    /// Until nothing shows for the time of the linger. An error is a text for
    /// the user, with nothing from the host in it.
    async fn drive(
        &self,
        host: process::Host,
        show: Show,
        shown: &mut watch::Receiver<Option<Show>>,
        token: &RunToken,
    ) -> Result<(), String> {
        let ended = || {
            let log = self.program.log.iter().map(|dir| dir.join(LOG));
            let log: String = log.map(|log| log.display().to_string()).collect();
            format!("The widget host ended. See {log}")
        };
        let mut clicks = self.clicks.subscribe();
        let mut tree = Tree::new(self.hosts.fetch_add(1, Ordering::Relaxed) + 1);
        let mut nodes = HashMap::new();
        // Its group ends when it drops.
        let mut host = host;
        let mut stdout = BufReader::new(&mut host.stdout);
        let mut line = Vec::new();
        let mut out = request(&show);
        let mut stop = None;
        loop {
            if out.len() > MAX_LINE {
                return Err("The widget host does not answer".into());
            }
            let room = (MAX_LINE + 1 - line.len()) as u64;
            let mut limited = (&mut stdout).take(room);
            tokio::select! {
                // Cancel safe: the start of a line stays in `line`.
                read = limited.read_until(b'\n', &mut line) => {
                    read.map_err(|_| ended())?;
                    if line.last() != Some(&b'\n') {
                        return Err(if line.len() > MAX_LINE {
                            "A widget sent a line over 1 MiB".into()
                        } else {
                            ended()
                        });
                    }
                    if let Ok(line) = serde_json::from_slice(&line)
                        && !self.read(line, &mut tree, &mut nodes, token)
                    {
                        return Err("The widgets have over 2000 elements".into());
                    }
                    line.clear();
                }
                sent = host.stdin.write(&out), if !out.is_empty() => {
                    out.drain(..sent.map_err(|_| ended())?);
                }
                changed = shown.changed() => {
                    changed.map_err(|_| ended())?;
                    match &*shown.borrow_and_update() {
                        Some(show) => {
                            stop = None;
                            self.set_cards(show, token);
                            nodes.retain(|id, _| show.widgets.iter().any(|w| w.id == *id));
                            out.extend(request(show));
                        }
                        None => {
                            stop.get_or_insert_with(|| Instant::now() + self.program.linger);
                        }
                    }
                }
                click = clicks.recv() => {
                    if let Some(node) = click.ok().and_then(|element| tree.clicked(element)) {
                        let event = json!({"elementId": node, "eventType": "click"});
                        out.extend(format!("{}\n", json!({ "event": event })).bytes());
                    }
                }
                _ = sleep_until(stop.unwrap_or_else(Instant::now)), if stop.is_some() => {
                    return Ok(());
                }
            }
        }
    }

    /// False past the limit of the tree.
    fn read(
        &self,
        line: Line,
        tree: &mut Tree,
        nodes: &mut HashMap<String, u32>,
        token: &RunToken,
    ) -> bool {
        match line {
            Line::Batch(batch) => {
                if !tree.apply(&batch) {
                    return false;
                }
                token.write(&self.data, |state| {
                    for card in &mut state.cards {
                        let node = nodes.get(&card.id);
                        // The card of a node that is gone waits for the next one.
                        if let Some(view) = node.and_then(|node| tree.view(*node)) {
                            card.view = Some(Arc::new(view));
                        }
                    }
                });
            }
            Line::Card { id, node } => {
                self.write_card(&id, token, |card| {
                    card.error = None;
                    if let Some(view) = tree.view(node) {
                        card.view = Some(Arc::new(view));
                    }
                    nodes.insert(id.clone(), node);
                });
            }
            Line::Error { id, message } => {
                nodes.remove(&id);
                self.write_card(&id, token, |card| {
                    card.view = None;
                    card.error = Some(shown(&message, MAX_ERROR));
                });
            }
        }
        true
    }

    fn write_card(&self, id: &str, token: &RunToken, f: impl FnOnce(&mut Card)) {
        token.write(&self.data, |state| {
            if let Some(card) = state.cards.iter_mut().find(|card| card.id == id) {
                f(card);
            }
        });
    }

    fn set_cards(&self, show: &Show, token: &RunToken) {
        token.write(&self.data, |state| {
            let old = std::mem::take(&mut state.cards);
            let card = |widget: &Widget| {
                let same = old.iter().find(|card| card.id == widget.id);
                same.cloned().unwrap_or_else(|| Card {
                    id: widget.id.clone(),
                    ..Card::default()
                })
            };
            state.cards = show.widgets.iter().map(card).collect();
        });
    }

    fn fail(&self, message: &str, token: &RunToken) {
        token.write(&self.data, |state| {
            for card in &mut state.cards {
                card.view = None;
                card.error = Some(message.into());
            }
        });
    }
}

impl ManagedService for WidgetsSubscriber {
    fn name(&self) -> &'static str {
        "Widgets"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    fn start(&self) {
        let this = self.clone();
        self.begin(self.clone(), Self::execute)
            .supervise(self.name(), move |token| this.clone().run(token));
    }

    fn stop(&self) {
        self.lifecycle.stop();
        self.data.update_if_changed(|state| state.cards.clear());
    }
}

/// The theme first, so a card mounts with it.
fn request(show: &Show) -> Vec<u8> {
    let widget = |w: &Widget| json!({"id": w.id, "file": w.file.to_string_lossy()});
    let widgets: Vec<_> = show.widgets.iter().map(widget).collect();
    let (theme, widgets) = (json!({"theme": show.theme}), json!({ "widgets": widgets }));
    format!("{theme}\n{widgets}\n").into_bytes()
}

fn runtime_dir() -> Option<PathBuf> {
    let absolute = |var| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let data = absolute("XDG_DATA_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/share")))?;
    Some(data.join("gpuishell/widgets"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use futures_signals::signal::SignalExt;
    use futures_util::StreamExt;

    use super::*;
    use crate::process::tests::{ends, pid_in};

    const NO_LINGER: Duration = Duration::from_millis(1);
    /// The view of card `a`: a click on node 1 or 2.
    const VIEW: &str = r#"
        echo '{"batch":[["createElement",1,"div"],["setEventListener",1,"click",true]]}'
        echo '{"batch":[["createElement",2,"text"],["setEventListener",2,"click",true]]}'
        echo '{"batch":[["setText",2,"one"],["appendChild",1,2]]}'
        echo '{"card":{"id":"a","node":1}}'
    "#;

    /// A started service with `script` as its host, which runs in the folder.
    fn service(name: &str, script: &str, linger: Duration) -> (WidgetsSubscriber, PathBuf) {
        let root = std::env::temp_dir().join(format!("gpuishell-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("node_modules/gpuix-svelte")).unwrap();
        let service = WidgetsSubscriber::with(Program {
            program: "sh",
            args: vec!["-c".into(), script.into()],
            dir: Some(root.clone()),
            log: Some(root.join("log")),
            linger,
        });
        service.start();
        (service, root)
    }

    fn cards(ids: &[&str]) -> Option<Show> {
        let widget = |id: &&str| Widget {
            id: id.to_string(),
            file: format!("/{id}/W.svelte").into(),
        };
        Some(Show {
            widgets: ids.iter().map(widget).collect(),
            theme: [("text".into(), "#fff".into())].into(),
        })
    }

    async fn until(service: &WidgetsSubscriber, f: impl Fn(&WidgetsState) -> bool) -> Vec<Card> {
        let mut states = service.subscribe().to_stream();
        let found = async { while !f(&states.next().await.unwrap()) {} };
        let found = tokio::time::timeout(Duration::from_secs(10), found).await;
        assert!(found.is_ok(), "{:?}", service.get());
        service.get().cards
    }

    /// The error of the first card.
    async fn error(service: &WidgetsSubscriber) -> String {
        let cards = until(service, |state| {
            state.cards.first().is_some_and(|card| card.error.is_some())
        });
        cards.await.remove(0).error.unwrap()
    }

    fn text(cards: &[Card]) -> Option<&str> {
        match &cards.first()?.view.as_ref()?.children.first()?.kind {
            Kind::Text(text) => Some(text),
            _ => None,
        }
    }

    #[tokio::test]
    async fn the_cards_follow_the_lines_and_a_click_comes_back() {
        let script = format!(
            r#"read -r theme; read -r widgets; echo "$theme $widgets" >in
            echo junk; echo '{{"other":1}}'; echo '{{"card":{{"id":"z","node":1}}}}'
            {VIEW}
            printf '%s\n' '{{"error":{{"id":"b","message":"no\u0007way"}}}}'
            read -r event; echo "$event" >event
            echo '{{"batch":[["setText",2,"two"]]}}'
            echo '{{"card":{{"id":"b","node":2}}}}'
            echo '{{"error":{{"id":"a","message":"gone"}}}}'
            echo '{{"batch":[["setText",2,"three"]]}}'
            read -r end"#
        );
        let (service, root) = service("widget-lines", &script, NO_LINGER);
        service.show(cards(&["b", "a"]));
        let cards = until(&service, |state| {
            let [b, a] = &state.cards[..] else {
                return false;
            };
            b.error.is_some() && a.view.is_some()
        });
        let cards = cards.await;
        assert_eq!((&*cards[0].id, &*cards[1].id), ("b", "a"));
        assert_eq!(cards[0].error.as_deref(), Some("no way"));
        assert_eq!(text(&cards[1..]), Some("one"));
        let sent = fs::read_to_string(root.join("in")).unwrap();
        let sent = serde_json::Deserializer::from_str(&sent).into_iter::<Value>();
        let widgets = json!([
            {"id": "b", "file": "/b/W.svelte"},
            {"id": "a", "file": "/a/W.svelte"},
        ]);
        assert_eq!(
            sent.map(Result::unwrap).collect::<Vec<_>>(),
            [
                json!({"theme": {"text": "#fff"}}),
                json!({ "widgets": widgets })
            ]
        );

        // The first is no element of this host.
        let element = cards[1].view.as_ref().unwrap().children[0].id;
        for id in [2, element] {
            service.dispatch(WidgetsCommand::Click(id));
        }
        let three = Kind::Text("three".into());
        let is_three = |card: &Card| card.view.as_ref().is_some_and(|view| view.kind == three);
        let cards = until(&service, |state| is_three(&state.cards[0])).await;
        assert_eq!(cards[1].error.as_deref(), Some("gone"));
        assert_eq!(cards[0].error, None);
        assert_eq!(cards[1].view, None);
        assert_eq!(
            fs::read_to_string(root.join("event")).unwrap(),
            "{\"event\":{\"elementId\":2,\"eventType\":\"click\"}}\n"
        );
        service.stop();
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn the_host_lingers_then_ends_and_its_views_stay() {
        let script = format!(
            r#"read -r theme; read -r widgets
            {VIEW}
            if [ -e pid ]; then
                echo $$ >pid2; read -r event; echo "$event" >event; read -r end
            fi
            echo $$ >pid
            while read -r end; do :; done"#
        );
        let linger = Duration::from_millis(400);
        let (service, root) = service("widget-linger", &script, linger);
        let pid = root.join("pid");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!pid.exists(), "nothing shows");

        service.show(cards(&["a"]));
        let shown = until(&service, |state| text(&state.cards).is_some()).await;
        let first = pid_in(&pid).await;
        service.show(None);
        tokio::time::sleep(linger / 2).await;
        service.show(cards(&["a"]));
        tokio::time::sleep(linger * 2).await;
        assert!(PathBuf::from(format!("/proc/{first}")).exists());

        service.show(None);
        assert!(ends(first).await);
        assert_eq!(service.get().cards, shown);

        service.show(cards(&["a"]));
        let second = pid_in(&root.join("pid2")).await;
        until(&service, |state| state.cards != shown).await;
        let old = shown[0].view.as_ref().unwrap().children[0].id;
        service.dispatch(WidgetsCommand::Click(old));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!root.join("event").exists());

        service.stop();
        assert!(ends(second).await);
        assert_eq!(service.get().cards, []);
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_missing_part_shows_on_the_card_until_the_next_show() {
        let (service, root) = service("widget-missing", "echo $$ >pid; read -r end", NO_LINGER);
        fs::remove_dir_all(root.join("node_modules")).unwrap();
        service.show(cards(&["a"]));
        let missing = format!("Install gpuix-svelte in {}", root.display());
        assert_eq!(error(&service).await, missing);

        fs::create_dir_all(root.join("node_modules/gpuix-svelte")).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!root.join("pid").exists());
        service.show(cards(&["a"]));
        pid_in(&root.join("pid")).await;
        service.stop();

        let program = Program {
            program: "gpuishell-no-such-program",
            args: vec![],
            dir: Some(root.clone()),
            log: Some(root.join("log")),
            linger: NO_LINGER,
        };
        let service = WidgetsSubscriber::with(program);
        service.start();
        service.show(cards(&["a"]));
        let missing = "gpuishell-no-such-program is not installed";
        assert_eq!(error(&service).await, missing);
        service.stop();
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_host_that_ends_or_prints_too_much_shows_why() {
        let log = |root: &PathBuf| root.join("log/host.log");
        let nodes = r#"i=0; while [ $i -le 2000 ]; do i=$((i+1))
            echo "{\"batch\":[[\"createElement\",$i,\"div\"]]}"; done; read -r end; read -r end; read -r end"#;
        for (name, script, why) in [
            ("ends", "echo secret >&2; exit 1", "The widget host ended"),
            (
                "line",
                "yes | tr -d '\\n'",
                "A widget sent a line over 1 MiB",
            ),
            ("nodes", nodes, "The widgets have over 2000 elements"),
        ] {
            let (service, root) = service(&format!("widget-{name}"), script, NO_LINGER);
            service.show(cards(&["a"]));
            let error = error(&service).await;
            assert!(error.starts_with(why), "{error}");
            if name == "ends" {
                assert!(error.ends_with(&log(&root).display().to_string()));
                assert_eq!(fs::read_to_string(log(&root)).unwrap(), "secret\n");
            }
            service.stop();
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[tokio::test]
    async fn an_endless_host_still_ends_after_the_linger() {
        let flood = r#"echo $$ >pid; yes '{"batch":[["appendChild",1,1]]}'"#;
        let (service, root) = service("widget-flood", flood, NO_LINGER);
        service.show(cards(&["a"]));
        let pid = pid_in(&root.join("pid")).await;
        service.show(None);
        assert!(ends(pid).await);
        assert_eq!(service.get().cards[0].error, None);
        service.stop();
        fs::remove_dir_all(root).unwrap();
    }
}
