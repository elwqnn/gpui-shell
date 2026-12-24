//! Every child the shell starts, apart from clipboard's tokio `wl-paste`/`wl-copy` pipes.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::mem::ManuallyDrop;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::pin::pin;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

use crate::jobs::report;
use rustix::process::{Pid, Signal, kill_process_group};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout};

/// Bytes of stderr that [`run`] keeps, from its end.
const STDERR_TAIL: usize = 4096;
/// The exit code of [`first_line_to`] for an empty line.
pub const EMPTY_LINE: i32 = 65;
/// A CR acts as Enter in a paste, so it goes with the newline. The line is in
/// no argument, as `printf` is a builtin, and in no environment.
const FIRST_LINE: &str = r#"unset line; line=$(head -n1 | tr -d '\r\n')
[ -n "$line" ] || exit 65
builtin printf %s "$line" | "$0" "$@""#;

/// Start `program` and reap it on a thread so it never lingers as a zombie.
pub fn spawn(program: &str, args: &[impl AsRef<OsStr>]) -> io::Result<()> {
    reap(program, Command::new(program).args(args), None)
}

/// [`spawn`] that [reports](report) `what` when `program` does not start, or
/// ends with a code that has `failed`. An end by a signal is no failure.
pub fn spawn_reported(
    program: &str,
    args: &[impl AsRef<OsStr>],
    what: &'static str,
    failed: fn(i32) -> bool,
) -> io::Result<()> {
    let watch = Some((what, failed));
    reap(program, Command::new(program).args(args), watch)
}

/// `text` as one word of an `sh` command.
pub fn sh_quoted(text: impl AsRef<OsStr>) -> OsString {
    let mut quoted = vec![b'\''];
    for byte in text.as_ref().as_bytes() {
        match byte {
            b'\'' => quoted.extend(br"'\''"),
            byte => quoted.push(*byte),
        }
    }
    quoted.push(b'\'');
    OsString::from_vec(quoted)
}

/// Open a link or a path. A failure is reported, without the target.
pub fn open(target: impl AsRef<OsStr>) {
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

fn silent(program: &str, args: &[impl AsRef<OsStr>]) -> Command {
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
    run_command("the program", command, time, max_bytes).await
}

/// [`run`] for a `command` that needs more than text arguments.
pub(crate) async fn run_command(
    program: &str,
    command: tokio::process::Command,
    time: Duration,
    max_bytes: usize,
) -> io::Result<Output> {
    limited(program, command, async { Ok(b"") }, time, max_bytes).await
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
    let mut group = Group::of(&child, Signal::KILL);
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

/// Run `program` until it ends or `stop` resolves, and capture the end of its
/// stderr. On `stop` its process group gets a SIGINT, then `grace` to end by
/// itself. A dropped future and the death of the shell send a SIGINT too.
pub async fn run_until(
    program: &str,
    args: &[&str],
    stop: impl Future<Output = ()>,
    grace: Duration,
) -> io::Result<Output> {
    let mut child = tokio::process::Command::new("setpriv")
        .args(["--pdeathsig", "INT", "--"])
        // Its last lines find no reader when the shell is gone.
        .args(["env", "--ignore-signal=PIPE", program])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let mut group = Group::of(&child, Signal::INT);
    let mut work = pin!(end_of(&mut child));
    let ended = tokio::select! {
        ended = &mut work => ended,
        () = stop => {
            group.signal();
            tokio::time::timeout(grace, work).await.unwrap_or_else(|_| {
                group.1 = Signal::KILL;
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("{program} did not end in {grace:?}"),
                ))
            })
        }
    };
    if ended.is_ok() {
        group.0 = None;
    }
    ended
}

/// Wait for the end of `child`, with no time limit, and capture the end of its
/// stderr. On `stop` its process group is killed: `None`, once it is gone. When
/// the future drops, `child` goes on. It needs a group and a pipe of its own.
pub(crate) async fn wait_or_kill(
    mut child: Child,
    stop: impl Future<Output = ()>,
) -> io::Result<Option<Output>> {
    // No signal from a drop.
    let group = ManuallyDrop::new(Group::of(&child, Signal::KILL));
    let mut work = pin!(end_of(&mut child));
    tokio::select! {
        ended = &mut work => ended.map(Some),
        () = stop => {
            group.signal();
            work.await.map(|_| None)
        }
    }
}

/// The status and the end of the stderr of `child`, once it ends.
async fn end_of(child: &mut Child) -> io::Result<Output> {
    let Some(stderr) = child.stderr.take() else {
        return Err(io::Error::other("the program has no pipes"));
    };
    let stderr = read_tail(stderr, STDERR_TAIL).await?;
    let status = child.wait().await?;
    Ok(Output {
        status,
        stdout: Vec::new(),
        stderr,
    })
}

/// Run `command` to its end, for `time` at most, and drop all that it prints.
/// An exit code other than 0 is an error.
pub async fn succeed(mut command: Command, time: Duration) -> io::Result<()> {
    command.stdout(Stdio::null());
    finish(command, time).await
}

/// [`succeed`], and the unread output of `command`: a secret goes from one
/// program to the next in this pipe, and never into the memory of the shell.
pub async fn produce(mut command: Command, time: Duration) -> io::Result<io::PipeReader> {
    let (reader, writer) = io::pipe()?;
    command.stdout(writer);
    finish(command, time).await?;
    Ok(reader)
}

async fn finish(mut command: Command, time: Duration) -> io::Result<()> {
    command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = tokio::process::Command::from(command).spawn()?;
    let mut group = Group::of(&child, Signal::KILL);
    let status = tokio::time::timeout(time, child.wait())
        .await
        .map_err(|_| io::ErrorKind::TimedOut)??;
    group.0 = None;
    match status.success() {
        true => Ok(()),
        false => Err(io::Error::other(status.to_string())),
    }
}

/// The command that gives the first line of `from`, without its end, to the
/// stdin of `program`. It exits with 127 when `program` is missing, and with
/// [`EMPTY_LINE`] before it starts `program` when there is nothing to give.
pub fn first_line_to(from: io::PipeReader, program: &str, args: &[&str]) -> Command {
    let mut command = Command::new("bash");
    command
        // `-p`: the options, startup file and functions of the user stay out.
        .args(["-p", "-c", FIRST_LINE, program])
        .args(args)
        .stdin(from)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// A child that runs until this drops. Then its whole process group ends.
pub(crate) struct Host {
    // Before `_child`: its pid is not reaped yet when the group ends.
    _group: Group,
    _child: Child,
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
}

/// Start `command` with its stderr in `log`.
pub(crate) fn host(mut command: tokio::process::Command, log: File) -> io::Result<Host> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log)
        .process_group(0)
        .spawn()?;
    let group = Group::of(&child, Signal::KILL);
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(io::Error::other("the program has no pipes"));
    };
    Ok(Host {
        _group: group,
        _child: child,
        stdin,
        stdout,
    })
}

/// Gets its signal when this drops.
struct Group(Option<Pid>, Signal);

impl Group {
    fn of(child: &Child, signal: Signal) -> Self {
        Self(child.id().and_then(|id| Pid::from_raw(id as i32)), signal)
    }

    fn signal(&self) {
        if let Some(pid) = self.0 {
            let _ = kill_process_group(pid, self.1);
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.signal();
    }
}

/// The last line of `text` that is not empty.
pub(crate) fn last_line(text: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(text);
    let mut lines = text.lines().rev().map(str::trim);
    lines.find(|line| !line.is_empty()).map(String::from)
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
pub(crate) mod tests {
    use std::future::pending;

    use super::*;

    const NO_ARGS: &[&str] = &[];
    const LONG: Duration = Duration::from_secs(20);

    async fn sh(script: &str, time: Duration, max_bytes: usize) -> io::Result<Output> {
        run("sh", &["-c", script], b"", time, max_bytes).await
    }

    /// The pid that a script wrote, once it did.
    pub(crate) async fn pid_in(path: &std::path::Path) -> i32 {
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

    pub(crate) async fn ends(pid: i32) -> bool {
        for _ in 0..200 {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"));
            if stat.is_err() || stat.is_ok_and(|stat| stat.contains(") Z ")) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }

    pub(crate) fn pid_file(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("gpuishell-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[tokio::test]
    async fn a_host_ends_with_its_group_when_it_drops() {
        let (pids, log) = (pid_file("host"), pid_file("host-log"));
        let mut command = tokio::process::Command::new("sh");
        let script = r#"echo log >&2; sleep 60 & echo $! >"$0"; read -r line; echo "$line"; wait"#;
        command.args(["-c", script]).arg(&pids);
        let mut host = host(command, File::create(&log).unwrap()).unwrap();
        let sleep = pid_in(&pids).await;
        host.stdin.write_all(b"in\n").await.unwrap();
        let mut line = [0; 3];
        host.stdout.read_exact(&mut line).await.unwrap();
        assert_eq!(&line, b"in\n");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "log\n");
        drop(host);
        assert!(ends(sleep).await);
        for file in [pids, log] {
            std::fs::remove_file(file).unwrap();
        }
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

    fn script(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[tokio::test]
    async fn the_first_line_goes_from_program_to_program() {
        for (printed, line) in [
            ("s3cret\\r\\nuser: me\\n", "s3cret"),
            ("  a b\\\\$x \\n", "  a b\\$x "),
            ("no end", "no end"),
        ] {
            let command = script(&format!("printf '{printed}'"));
            let from = produce(command, LONG).await.expect("exits with 0");
            let output = first_line_to(from, "cat", &[])
                .stdout(Stdio::piped())
                .output()
                .expect("runs");
            assert_eq!(output.stdout, line.as_bytes());
        }
        let from = produce(script("echo x"), LONG).await.expect("exits with 0");
        let missing = first_line_to(from, "gpuishell-no-such-program", &[]).status();
        assert_eq!(missing.expect("bash runs").code(), Some(127));
    }

    #[tokio::test]
    async fn an_empty_first_line_starts_no_program() {
        for printed in ["", "\\n", "\\nsecond\\n", "\\r\\nsecond\\n"] {
            let from = produce(script(&format!("printf '{printed}'")), LONG)
                .await
                .expect("exits with 0");
            let output = first_line_to(from, "echo", &["started"])
                .stdout(Stdio::piped())
                .output()
                .expect("runs");
            assert_eq!(output.status.code(), Some(EMPTY_LINE), "{printed:?}");
            assert_eq!(output.stdout, b"");
        }
    }

    #[tokio::test]
    async fn the_line_is_in_no_argument_and_no_environment() {
        let startup = pid_file("startup");
        std::fs::write(&startup, "set -a").expect("a file");
        let look = "cat /proc/$$/environ /proc/$$/cmdline /proc/$PPID/cmdline; cat >&2";
        for (key, value) in [
            ("line", "exported"),
            ("SHELLOPTS", "allexport"),
            ("BASH_ENV", startup.to_str().expect("a name")),
            ("BASH_FUNC_head%%", "() { echo changed; }"),
        ] {
            let from = produce(script("echo s3cret"), LONG)
                .await
                .expect("exits with 0");
            let output = first_line_to(from, "sh", &["-c", look])
                .env(key, value)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .expect("runs");
            assert_eq!(output.stderr, b"s3cret", "{key}");
            let seen = String::from_utf8_lossy(&output.stdout);
            assert!(!seen.contains("s3cret"), "{key}");
        }
        let _ = std::fs::remove_file(startup);
    }

    #[tokio::test]
    async fn no_output_goes_to_the_streams_of_the_shell() {
        let null = |fd| script(&format!("test /proc/self/fd/{fd} -ef /dev/null"));
        for fd in [0, 1, 2] {
            succeed(null(fd), LONG).await.expect("is /dev/null");
        }
        produce(null(2), LONG).await.expect("is /dev/null");
    }

    #[tokio::test]
    async fn a_failed_producer_gives_no_output() {
        let failed = produce(script("echo half; exit 2"), LONG).await;
        assert_eq!(failed.unwrap_err().to_string(), "exit status: 2");
        let missing = produce(Command::new("gpuishell-no-such-program"), LONG).await;
        assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);

        let file = pid_file("produce");
        let waits = script(&format!("sleep 60 & echo $! > '{}'; wait", file.display()));
        let late = produce(waits, Duration::from_millis(500)).await;
        assert_eq!(late.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(ends(pid_in(&file).await).await);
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

    /// Writes its pid, then runs until a SIGINT, which writes "done".
    fn until_int(pid: &Path, done: &Path) -> String {
        format!(
            "trap 'echo last >&2; echo done > \"{}\"; exit 0' INT; echo $$ > '{}'; \
             while :; do sleep 0.01; done",
            done.display(),
            pid.display(),
        )
    }

    #[tokio::test]
    async fn a_run_until_ends_by_itself_or_on_a_stop() {
        let script = "echo first >&2; echo last >&2; exit 3";
        let output = run_until("sh", &["-c", script], pending(), LONG).await;
        let output = output.expect("runs");
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(output.stderr, b"first\nlast\n");

        let (pid, done) = (pid_file("until"), pid_file("until-done"));
        let script = until_int(&pid, &done);
        let stop = async {
            let _ = pid_in(&pid).await;
        };
        let output = run_until("sh", &["-c", &script], stop, LONG).await;
        let output = output.expect("runs");
        assert!(output.status.success() && done.exists());
        assert_eq!(output.stderr, b"last\n");
        for file in [pid, done] {
            let _ = std::fs::remove_file(file);
        }
    }

    #[tokio::test]
    async fn a_run_until_past_its_grace_is_killed() {
        let file = pid_file("grace");
        let script = format!(
            "trap '' INT; echo $$ > '{}'; while :; do sleep 0.01; done",
            file.display()
        );
        let stop = async {
            let _ = pid_in(&file).await;
        };
        let grace = Duration::from_millis(300);
        let error = run_until("sh", &["-c", &script], stop, grace).await;
        assert_eq!(error.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(ends(pid_in(&file).await).await);
        let _ = std::fs::remove_file(file);
    }

    #[tokio::test]
    async fn a_dropped_run_until_can_finish_its_work() {
        let (file, done) = (pid_file("until-drop"), pid_file("until-drop-done"));
        let script = until_int(&file, &done);
        let task =
            tokio::spawn(async move { run_until("sh", &["-c", &script], pending(), LONG).await });
        let pid = pid_in(&file).await;
        task.abort();
        assert!(ends(pid).await && done.exists());
        for file in [file, done] {
            let _ = std::fs::remove_file(file);
        }
    }

    #[tokio::test]
    async fn a_child_ends_on_a_stop_and_outlives_a_drop() {
        let start = |script: String| {
            let mut command = tokio::process::Command::new("sh");
            command.args(["-c", &script]).stderr(Stdio::piped());
            command.process_group(0).spawn().expect("sh starts")
        };
        let (file, done) = (pid_file("kill"), pid_file("kill-done"));
        let script = format!("sleep 60 & echo $! > '{}'; wait", file.display());
        let stop = async {
            let _ = pid_in(&file).await;
        };
        let stopped = wait_or_kill(start(script), stop).await;
        assert!(stopped.expect("runs").is_none());
        assert!(ends(pid_in(&file).await).await);
        std::fs::remove_file(&file).expect("the script wrote it");

        let script = format!(
            "echo $$ > '{}'; sleep 0.3; echo > '{}'",
            file.display(),
            done.display()
        );
        let task = tokio::spawn(wait_or_kill(start(script), pending()));
        let pid = pid_in(&file).await;
        task.abort();
        assert!(ends(pid).await && done.exists());
        for file in [file, done] {
            let _ = std::fs::remove_file(file);
        }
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
        let missing = spawn_reported("gpuishell-no-such-program", NO_ARGS, "missing", |_| false);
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
    fn a_quoted_text_is_one_word_for_sh() {
        let texts: [&[u8]; 9] = [
            b"",
            b"a  b",
            b"it's '",
            b"\"$HOME\" $(id) `id`",
            b"-n",
            b"a\nb\n",
            b"\\ \\' %u %%",
            b"*;&|<>#~!",
            b"\xff'\xc3",
        ];
        for text in texts {
            let mut script = OsString::from("printf '[%s]' ");
            script.push(sh_quoted(OsStr::from_bytes(text)));
            script.push(" end");
            let output = Command::new("sh").arg("-c").arg(script).output().unwrap();
            assert_eq!(output.stdout, [b"[", text, b"][end]"].concat());
        }
    }

    #[test]
    fn a_missing_program_is_an_error() {
        assert!(spawn("false", NO_ARGS).is_ok());
        assert!(spawn("gpuishell-no-such-program", NO_ARGS).is_err());
    }
}
