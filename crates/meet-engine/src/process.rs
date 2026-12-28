//! Child process helpers.

use std::ffi::OsStr;
use std::process::{Command, Stdio};
use std::time::Instant;

use tracing::info;

use crate::EngineError;

/// Lines of a failed program's log worth showing.
const DETAIL_LINES: usize = 12;

/// Runs a command quietly and returns its stdout. On failure the error carries its last
/// log lines.
pub fn capture(command: &mut Command) -> Result<Vec<u8>, EngineError> {
    let program = name(command);
    let started = Instant::now();
    let output = match command.stdin(Stdio::null()).output() {
        Ok(output) => output,
        Err(source) => return Err(EngineError::Spawn { program, source }),
    };
    info!(program, elapsed_ms = started.elapsed().as_millis() as u64, status = %output.status, "Command finished");
    if output.status.success() {
        return Ok(output.stdout);
    }
    let log = if output.stderr.is_empty() {
        &output.stdout
    } else {
        &output.stderr
    };
    Err(EngineError::Failed {
        program,
        status: output.status,
        detail: tail(&String::from_utf8_lossy(log)),
    })
}

/// Runs a command that reports its own progress on the terminal.
pub fn interactive(command: &mut Command) -> Result<(), EngineError> {
    let program = name(command);
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(EngineError::Failed {
            program,
            status,
            detail: "see the output above".to_owned(),
        }),
        Err(source) => Err(EngineError::Spawn { program, source }),
    }
}

fn name(command: &Command) -> String {
    let program = command.get_program();
    std::path::Path::new(program)
        .file_name()
        .map_or(program, OsStr::new)
        .to_string_lossy()
        .into_owned()
}

fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().collect();
    lines[lines.len().saturating_sub(DETAIL_LINES)..].join("\n")
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::{capture, tail};
    use crate::EngineError;

    #[test]
    fn reports_output_and_failure() {
        assert!(matches!(capture(Command::new("/bin/echo").arg("hi")), Ok(out) if out == b"hi\n"));
        let failed = capture(Command::new("/bin/sh").args(["-c", "echo why >&2; exit 3"]));
        assert!(matches!(failed, Err(EngineError::Failed { detail, .. }) if detail == "why"));
        assert!(matches!(
            capture(&mut Command::new("/no/such/program")),
            Err(EngineError::Spawn { .. })
        ));
    }

    #[test]
    fn keeps_the_last_lines() {
        let log: String = (0..50).map(|n| format!("{n}\n")).collect();
        assert!(tail(&log).starts_with("38\n") && tail(&log).ends_with("49"));
    }
}
