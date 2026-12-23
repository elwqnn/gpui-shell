//! Every child the shell starts, apart from clipboard's tokio `wl-paste`/`wl-copy` pipes.

use std::io;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

use crate::jobs::report;
use rustix::process::{Pid, Signal, kill_process_group};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Bytes of stderr that [`run`] keeps, from its end.
const STDERR_TAIL: usize = 4096;

/// Start `program` and reap it on a thread so it never lingers as a zombie.
pub fn spawn(program: &str, args: &[&str]) -> io::Result<()> {
    reap(program, Command::new(program).args(args), None)
}

/// [`spawn`] that [reports](report) `what` when `program` does not start, or
/// ends with a code that has `failed`. An end by a signal is no failure.
pub fn spawn_reported(
    program: &str,
    args: &[&str],
    what: &'static str,
    failed: fn(i32) -> bool,
) -> io::Result<()> {
    let watch = Some((what, failed));
    reap(program, Command::new(program).args(args), watch)
}

/// Open a link or a path. A failure is reported, without the target.
pub fn open(target: &str) {
    let watch: Watch = ("Open", |code| code != 0);
    if let Err(err) = reap("xdg-open", &mut silent("xdg-open", &[target]), Some(watch)) {
        tracing::warn!("xdg-open did not start: {err}");
    }
}

/// [`spawn`] for private arguments: the name of `program` and what it prints
/// stay out of our log.
pub fn spawn_silent(program: &str, args: &[&str]) -> io::Result<()> {
    reap("A silent program", &mut silent(program, args), None)
}

fn silent(program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// What to report, and the exit codes that are a failure.
type Watch = (&'static str, fn(i32) -> bool);

fn reap(label: &str, command: &mut Command, watch: Option<Watch>) -> io::Result<()> {
    let mut child = command.spawn().inspect_err(|_| {
        if let Some((what, _)) = watch {
            report(what);
        }
    })?;
    let label = label.to_string();
    thread::spawn(move || match child.wait() {
        Ok(status) if !status.success() => match watch {
            Some((what, failed)) if status.code().is_some_and(failed) => {
                tracing::warn!("{label} exited with {status}");
                report(what);
            }
            _ => tracing::debug!("{label} exited with {status}"),
        },
        Err(err) => tracing::warn!("Failed to reap {label}: {err}"),
        Ok(_) => {}
    });
    Ok(())
}

/// Run `program` to completion, blocking, and capture its output.
pub fn output(program: &str, args: &[&str]) -> io::Result<Output> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
}

/// Run `program` on `input` and capture its output, for `time` and `max_bytes`
/// of stdout at most. Past a limit, or when the future drops, its whole process
/// group ends. After a normal exit, what it left in the background stays.
pub async fn run(
    program: &str,
    args: &[&str],
    input: &[u8],
    time: Duration,
    max_bytes: usize,
) -> io::Result<Output> {
    run_when(program, args, async { Ok(input) }, time, max_bytes).await
}

/// [`run`], for a program that starts now and acts when `input` comes. If it
/// never does, or is an error, the program ends before its stdin closes.
pub async fn run_when(
    program: &str,
    args: &[&str],
    input: impl Future<Output = io::Result<impl AsRef<[u8]>>>,
    time: Duration,
    max_bytes: usize,
) -> io::Result<Output> {
    let mut command = tokio::process::Command::new(program);
    command.args(args);
    limited(program, command, input, time, max_bytes).await
}

/// [`run`] for the file `program` in the folder `dir`, with an empty input.
pub async fn run_in(
    dir: &Path,
    program: &Path,
    time: Duration,
    max_bytes: usize,
) -> io::Result<Output> {
    let mut command = tokio::process::Command::new(program);
    command.current_dir(dir);
    limited("the program", command, async { Ok(b"") }, time, max_bytes).await
}

async fn limited(
    program: &str,
    mut command: tokio::process::Command,
    input: impl Future<Output = io::Result<impl AsRef<[u8]>>>,
    time: Duration,
    max_bytes: usize,
) -> io::Result<Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    // Declared after `child`, so it drops first: the pid is not reaped yet and
    // the stdin that waits for `input` is still open.
    let mut group = Group(child.id().and_then(|id| Pid::from_raw(id as i32)));
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(io::Error::other(format!("{program} has no pipes")));
    };
    let work = async {
        let write = async {
            let input = input.await?;
            match child.stdin.take() {
                Some(stdin) => write_all(stdin, input.as_ref()).await,
                None => Ok(()),
            }
        };
        let ((), stdout, stderr) = tokio::try_join!(
            write,
            read_up_to(stdout, max_bytes, program),
            read_tail(stderr, STDERR_TAIL)
        )?;
        let status = child.wait().await?;
        group.0 = None;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    };
    tokio::time::timeout(time, work).await.unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{program} did not end in {time:?}"),
        ))
    })
}

struct Group(Option<Pid>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            let _ = kill_process_group(pid, Signal::KILL);
        }
    }
}

/// A program may end before it reads all of its input.
async fn write_all(mut to: impl AsyncWrite + Unpin, input: &[u8]) -> io::Result<()> {
    match to.write_all(input).await {
        Err(err) if err.kind() != io::ErrorKind::BrokenPipe => Err(err),
        _ => Ok(()),
    }
}

async fn read_up_to(
    from: impl AsyncRead + Unpin,
    max_bytes: usize,
    program: &str,
) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    from.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("{program} wrote more than {max_bytes} bytes"),
        ));
    }
    Ok(bytes)
}

async fn read_tail(mut from: impl AsyncRead + Unpin, keep: usize) -> io::Result<Vec<u8>> {
    let mut tail = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        let read = from.read(&mut chunk).await?;
        if read == 0 {
            return Ok(tail);
        }
        tail.extend_from_slice(&chunk[..read]);
        tail.drain(..tail.len().saturating_sub(keep));
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;

    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    async fn sh(script: &str, time: Duration, max_bytes: usize) -> io::Result<Output> {
        run("sh", &["-c", script], b"", time, max_bytes).await
    }

    /// The pid that a script wrote, once it did.
    async fn pid_in(path: &std::path::Path) -> i32 {
        loop {
            if let Some(pid) = std::fs::read_to_string(path)
                .ok()
                .and_then(|text| text.strip_suffix('\n')?.parse().ok())
            {
                return pid;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn ends(pid: i32) -> bool {
        for _ in 0..200 {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"));
            if stat.is_err() || stat.is_ok_and(|stat| stat.contains(") Z ")) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }

    fn pid_file(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("gpuishell-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[tokio::test]
    async fn a_run_returns_its_output_and_the_end_of_stderr() {
        let output = sh(
            "echo out; yes error | head -n 5000 >&2; echo last >&2; exit 3",
            LONG,
            64,
        )
        .await
        .expect("runs");
        assert_eq!(output.stdout, b"out\n");
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(output.stderr.len(), STDERR_TAIL);
        assert!(output.stderr.ends_with(b"last\n"));
        let missing = run("gpuishell-no-such-program", &[], b"", LONG, 64).await;
        assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn a_run_gets_its_input_even_when_it_reads_none() {
        let input = vec![b'x'; 1 << 20];
        let copied = run("cat", &[], &input, LONG, 1 << 20).await.expect("runs");
        assert_eq!(copied.stdout, input);
        let ignored = run("true", &[], &input, LONG, 0).await.expect("runs");
        assert!(ignored.status.success());
    }

    #[tokio::test]
    async fn a_program_with_no_input_ends_before_it_acts() {
        let (file, acted) = (pid_file("gate"), pid_file("acted"));
        let script = format!(
            "echo $$ > '{}'; cat >/dev/null; echo > '{}'",
            file.display(),
            acted.display()
        );
        let gated = |script: String, input: Option<&'static str>, file: std::path::PathBuf| async move {
            let input = async {
                pid_in(&file).await;
                input.ok_or(io::ErrorKind::Interrupted.into())
            };
            run_when("sh", &["-c", &script], input, LONG, 64).await
        };

        let error = gated(script.clone(), None, file.clone()).await;
        assert_eq!(error.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(ends(pid_in(&file).await).await && !acted.exists());
        std::fs::remove_file(&file).expect("the first run wrote it");

        let waits = script.clone();
        let task = tokio::spawn(async move {
            run_when(
                "sh",
                &["-c", &waits],
                pending::<io::Result<&str>>(),
                LONG,
                64,
            )
            .await
        });
        let pid = pid_in(&file).await;
        task.abort();
        assert!(ends(pid).await && !acted.exists());

        let output = gated(script, Some("go"), file.clone()).await;
        assert!(output.expect("runs").status.success() && acted.exists());
        for file in [file, acted] {
            let _ = std::fs::remove_file(file);
        }
    }

    #[tokio::test]
    async fn a_run_past_its_time_leaves_no_orphan() {
        let file = pid_file("timeout");
        let script = format!("sleep 60 & echo $! > '{}'; wait", file.display());
        let error = sh(&script, Duration::from_millis(500), 64).await;
        assert_eq!(error.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(ends(pid_in(&file).await).await);
        let _ = std::fs::remove_file(file);
    }

    #[tokio::test]
    async fn a_run_with_too_much_output_leaves_no_orphan() {
        let file = pid_file("output");
        let script = format!("sleep 60 & echo $! > '{}'; yes", file.display());
        let error = sh(&script, LONG, 1000).await;
        assert_eq!(error.unwrap_err().kind(), io::ErrorKind::FileTooLarge);
        assert!(ends(pid_in(&file).await).await);
        assert_eq!(sh("printf 12345", LONG, 5).await.unwrap().stdout, b"12345");
        let _ = std::fs::remove_file(file);
    }

    #[tokio::test]
    async fn a_dropped_run_leaves_no_orphan() {
        let file = pid_file("drop");
        let script = format!("sleep 60 & echo $! > '{}'; wait", file.display());
        let task = tokio::spawn(async move { sh(&script, LONG, 64).await });
        let pid = pid_in(&file).await;
        task.abort();
        assert!(ends(pid).await);
        let _ = std::fs::remove_file(file);
    }

    #[tokio::test]
    async fn a_watched_program_reports_the_codes_that_failed() {
        let mut failures = crate::jobs::failures();
        // In this order, so that a wrong report comes before the last one.
        for (script, what) in [
            ("exit 1", "code 1"),
            ("kill -9 $$", "signal"),
            ("exit 127", "code 127"),
        ] {
            spawn_reported("sh", &["-c", script], what, |code| code == 127).expect("sh starts");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let missing = spawn_reported("gpuishell-no-such-program", &[], "missing", |_| false);
        assert!(missing.is_err());

        let mut reported = Vec::new();
        while reported.last() != Some(&"missing") {
            let what = tokio::time::timeout(LONG, failures.recv()).await;
            let what = what.expect("a report").expect("no lag");
            if ["code 1", "signal", "code 127", "missing"].contains(&what) {
                reported.push(what);
            }
        }
        assert_eq!(reported, ["code 127", "missing"]);
    }

    #[test]
    fn a_missing_program_is_an_error() {
        assert!(spawn("false", &[]).is_ok());
        assert!(spawn("gpuishell-no-such-program", &[]).is_err());
    }
}
