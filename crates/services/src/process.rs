//! Every child the shell starts, apart from clipboard's tokio `wl-paste`/`wl-copy` pipes.

use std::io;
use std::process::{Command, Output, Stdio};
use std::thread;

/// Start `program` and reap it on a thread so it never lingers as a zombie.
pub fn spawn(program: &str, args: &[&str]) -> io::Result<()> {
    let mut child = Command::new(program).args(args).spawn()?;
    let label = program.to_string();
    thread::spawn(move || match child.wait() {
        Ok(status) if !status.success() => tracing::debug!("{label} exited with {status}"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_program_is_an_error() {
        assert!(spawn("false", &[]).is_ok());
        assert!(spawn("gpuishell-no-such-program", &[]).is_err());
    }
}
