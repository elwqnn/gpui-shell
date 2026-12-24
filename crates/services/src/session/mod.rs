//! Session service: what the shell holds for the session on request, the night
//! light and the idle inhibitor. Both end with the run, and with the shell.

use std::future::Future;
use std::io::ErrorKind;
use std::time::Duration;

use anyhow::{Context, Result};
use futures_signals::signal::Mutable;
use tracing::warn;
use zbus::proxy;
use zbus::zvariant::OwnedFd;

use crate::compositor::{CompositorBackend, detect_backend};
use crate::core::MutableExt;
use crate::latest::Latest;
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};
use crate::process;

/// The night light writes a few lines; more than this is a program gone wrong.
const MAX_OUTPUT: usize = 1 << 20;

/// A switch of the session: on, or off with the reason it could not stay on,
/// short enough for a tile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionSwitch {
    pub on: bool,
    pub error: Option<String>,
}

impl SessionSwitch {
    const ON: Self = Self {
        on: true,
        error: None,
    };

    fn failed(error: impl Into<String>) -> Self {
        Self {
            on: false,
            error: Some(error.into()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionData {
    pub night_light: SessionSwitch,
    pub keep_awake: SessionSwitch,
}

crate::memory::heap_size!(SessionSwitch { error });
crate::memory::heap_size!(SessionData {
    night_light,
    keep_awake
});

/// Each command holds the wanted state, so a repeat changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionCommand {
    /// Warm the screen to this temperature in kelvin, or give the normal
    /// colours back.
    SetNightLight(Option<u16>),
    /// Hold an idle inhibitor, so the session does not lock or sleep.
    SetKeepAwake(bool),
}

#[derive(Debug, Clone, Default)]
pub struct SessionSubscriber {
    core: crate::ServiceCore<SessionData, SessionCommand>,
    night_light: Latest,
    keep_awake: Latest,
    /// Keep awake as the user left it. It outlives a run, and each start takes it up.
    stay_awake: Mutable<bool>,
}

impl std::ops::Deref for SessionSubscriber {
    type Target = crate::ServiceCore<SessionData, SessionCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl SessionSubscriber {
    pub fn new() -> Self {
        Self::default()
    }

    /// The part of keep awake that the app saves: set it before the start.
    pub fn stay_awake(&self) -> &Mutable<bool> {
        &self.stay_awake
    }

    async fn execute(self, command: SessionCommand, token: RunToken) -> Result<()> {
        match command {
            SessionCommand::SetNightLight(Some(kelvin)) => {
                let backend = detect_backend().context("no supported compositor")?;
                let (program, args) = night_light(backend, kelvin);
                self.start_night_light(program, args, &token);
            }
            SessionCommand::SetNightLight(None) => {
                self.night_light.begin();
                token.write(&self.data, |data| data.night_light = Default::default());
            }
            SessionCommand::SetKeepAwake(true) => {
                if self.data.lock_ref().keep_awake.on {
                    return Ok(());
                }
                let inhibitor = inhibit_idle().await.inspect_err(|_| {
                    token.write(&self.data, |data| {
                        data.keep_awake = SessionSwitch::failed("logind failed");
                    });
                })?;
                hold(&self.keep_awake, &token, async move {
                    // logind ends the inhibitor when its last fd closes.
                    let _inhibitor = inhibitor;
                    std::future::pending().await
                });
                token.write(&self.data, |data| data.keep_awake = SessionSwitch::ON);
                self.stay_awake.set_neq(true);
            }
            SessionCommand::SetKeepAwake(false) => {
                self.keep_awake.begin();
                token.write(&self.data, |data| data.keep_awake = Default::default());
                self.stay_awake.set_neq(false);
            }
        }
        Ok(())
    }

    fn start_night_light(&self, program: &'static str, args: Vec<String>, token: &RunToken) {
        if self.data.lock_ref().night_light.on {
            return;
        }
        // Before the child starts, so its failure comes after.
        token.write(&self.data, |data| data.night_light = SessionSwitch::ON);
        let (data, run) = (self.data.clone(), token.clone());
        hold(&self.night_light, token, async move {
            // Ends the child after a crash of the shell also.
            let mut command = vec!["--pdeathsig", "TERM", "--", program];
            command.extend(args.iter().map(String::as_str));
            let ended = process::run("setpriv", &command, b"", Duration::MAX, MAX_OUTPUT).await;

            let (error, detail) = match ended {
                Ok(output) => (
                    match output.status.code() {
                        Some(127) => format!("Needs {program}"),
                        _ => format!("{program} failed"),
                    },
                    format!(
                        "{}, {}",
                        output.status,
                        String::from_utf8_lossy(&output.stderr).trim()
                    ),
                ),
                Err(err) if err.kind() == ErrorKind::NotFound => {
                    ("Needs setpriv".into(), err.to_string())
                }
                Err(err) => (format!("{program} failed"), err.to_string()),
            };
            warn!("Night light ended, {error}: {detail}");
            run.write(&data, |data| {
                data.night_light = SessionSwitch::failed(error);
            });
        });
    }
}

impl ManagedService for SessionSubscriber {
    fn name(&self) -> &'static str {
        "Session"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    /// Nothing to listen to: a run only takes commands, the first one its own.
    fn start(&self) {
        let token = self.begin(self.clone(), Self::execute);
        self.data
            .update_if_changed(|data| *data = Default::default());
        token.active();
        if self.stay_awake.get() {
            self.dispatch(SessionCommand::SetKeepAwake(true));
        }
    }

    fn stop(&self) {
        self.lifecycle.stop();
        self.data
            .update_if_changed(|data| *data = Default::default());
    }
}

/// Drive `work` until the switch is set again or the run ends; what it owns
/// is released with it.
fn hold(switch: &Latest, token: &RunToken, work: impl Future<Output = ()> + Send + 'static) {
    let ticket = switch.begin();
    let (switch, token) = (switch.clone(), token.clone());
    tokio::spawn(async move {
        tokio::select! {
            biased;
            _ = switch.superseded(ticket) => {}
            _ = token.run_until_cancelled(work) => {}
        }
    });
}

/// The program that holds one colour temperature on this compositor.
fn night_light(backend: CompositorBackend, kelvin: u16) -> (&'static str, Vec<String>) {
    match backend {
        CompositorBackend::Hyprland => ("hyprsunset", vec!["-t".into(), kelvin.to_string()]),
        // It follows the sun between two temperatures and wants the day one
        // higher, so one kelvin apart holds the colour at any place and time.
        CompositorBackend::Niri | CompositorBackend::Mango => (
            "wlsunset",
            ["-l", "0", "-L", "0", "-t"]
                .map(String::from)
                .into_iter()
                .chain([
                    kelvin.to_string(),
                    "-T".into(),
                    (u32::from(kelvin) + 1).to_string(),
                ])
                .collect(),
        ),
    }
}

#[proxy(
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1",
    interface = "org.freedesktop.login1.Manager"
)]
trait LoginManager {
    /// Take an inhibitor lock, held until the returned fd closes.
    fn inhibit(&self, what: &str, who: &str, why: &str, mode: &str) -> zbus::Result<OwnedFd>;
}

async fn inhibit_idle() -> Result<OwnedFd> {
    let conn = crate::bus::system().await?;
    let manager = LoginManagerProxy::new(&conn).await?;
    Ok(manager
        .inhibit("idle", "gpuishell", "Keep awake", "block")
        .await?)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use futures_signals::signal::SignalExt;
    use rustix::process::{Pid, test_kill_process_group};

    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    /// The groups of the children that wrote their pid to `file`, once `count` did.
    async fn groups(file: &Path, count: usize) -> Vec<Pid> {
        let read = async {
            loop {
                let text = std::fs::read_to_string(file).unwrap_or_default();
                if text.matches('\n').count() >= count {
                    return text
                        .lines()
                        .filter_map(|pid| Pid::from_raw(pid.parse().ok()?))
                        .collect();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(LONG, read)
            .await
            .expect("a child starts")
    }

    async fn ends(group: Pid) {
        let end = async {
            while test_kill_process_group(group).is_ok() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(LONG, end)
            .await
            .expect("the group ends");
    }

    #[tokio::test]
    async fn the_night_light_is_one_child_that_off_and_a_stop_end() {
        let file = std::env::temp_dir().join(format!("gpuishell-{}-night", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let service = SessionSubscriber::new();
        let token = service.lifecycle.begin();
        let on = || {
            let script = format!("echo $$ >> '{}'; sleep 60 & wait", file.display());
            service.start_night_light("sh", vec!["-c".into(), script], &token);
        };

        on();
        on();
        let first = groups(&file, 1).await;
        let off = SessionCommand::SetNightLight(None);
        service.clone().execute(off, token.clone()).await.unwrap();
        assert_eq!(service.get(), SessionData::default());
        ends(first[0]).await;

        on();
        let both = groups(&file, 2).await;
        assert_eq!(both.len(), 2, "a second press starts no second child");
        assert!(service.get().night_light.on);
        service.stop();
        assert_eq!(service.get(), SessionData::default());
        ends(both[1]).await;
        let _ = std::fs::remove_file(file);
    }

    #[tokio::test]
    async fn a_night_light_that_ends_turns_off_and_names_the_program() {
        let service = SessionSubscriber::new();
        let token = service.lifecycle.begin();
        for (program, args, error) in [
            ("gpuishell-no-night", vec![], "Needs gpuishell-no-night"),
            ("sh", vec!["-c".into(), "exit 1".into()], "sh failed"),
        ] {
            service.start_night_light(program, args, &token);
            let failed = SessionData {
                night_light: SessionSwitch::failed(error),
                ..Default::default()
            };
            tokio::time::timeout(LONG, service.subscribe().wait_for(failed))
                .await
                .expect(error);
        }
    }

    /// No `await` between a start and a stop, so no command reaches logind.
    #[tokio::test]
    async fn keep_awake_comes_back_at_each_start_until_it_is_off() {
        let service = SessionSubscriber::new();
        service.start();
        assert_eq!(service.pending(), []);

        service.stay_awake().set(true);
        for starts in 1..=2 {
            service.start();
            assert_eq!(service.pending().len(), starts);
            assert_eq!(
                service.pending().last(),
                Some(&SessionCommand::SetKeepAwake(true))
            );
            service.stop();
            assert!(
                service.stay_awake().get(),
                "a stop is no choice of the user"
            );
        }

        let token = service.lifecycle.begin();
        let off = SessionCommand::SetKeepAwake(false);
        service.clone().execute(off, token).await.unwrap();
        assert!(!service.stay_awake().get());
    }

    #[test]
    fn each_compositor_gets_a_program_that_holds_the_temperature() {
        let line = |backend| {
            let (program, args) = night_light(backend, 4500);
            format!("{program} {}", args.join(" "))
        };
        let wlsunset = "wlsunset -l 0 -L 0 -t 4500 -T 4501";
        assert_eq!(line(CompositorBackend::Hyprland), "hyprsunset -t 4500");
        assert_eq!(line(CompositorBackend::Niri), wlsunset);
        assert_eq!(line(CompositorBackend::Mango), wlsunset);
    }
}
