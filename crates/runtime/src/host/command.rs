use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use super::{HostError, wait_for};

/// Runs `program` with `args`, failing when it exits non-zero or outlives
/// `timeout`.
pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<(), HostError> {
    finish(spawn(program, args, Stdio::null())?, program, args, timeout)
}

/// Like [`run`], and returns what the program wrote to its standard output.
pub fn output(program: &str, args: &[&str], timeout: Duration) -> Result<String, HostError> {
    let mut child = spawn(program, args, Stdio::piped())?;
    let stdout = child.stdout.take();
    finish(child, program, args, timeout)?;
    let mut text = String::new();
    if let Some(mut stdout) = stdout {
        stdout.read_to_string(&mut text)?;
    }
    Ok(text)
}

fn spawn(program: &str, args: &[&str], stdout: Stdio) -> Result<Child, HostError> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| HostError::Command {
            command: command_line(program, args),
            detail: error.to_string(),
        })
}

fn finish(
    mut child: Child,
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(), HostError> {
    let waited = wait_for(&command_line(program, args), timeout, || {
        Ok(child.try_wait()?)
    });
    let status = match waited {
        Ok(status) => status,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    if status.success() {
        Ok(())
    } else {
        Err(HostError::Command {
            command: command_line(program, args),
            detail: status.to_string(),
        })
    }
}

fn command_line(program: &str, args: &[&str]) -> String {
    format!("{program} {}", args.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_secs(5);

    #[test]
    fn output_returns_what_the_program_printed() -> Result<(), HostError> {
        assert_eq!(output("echo", &["1"], SHORT)?, "1\n");
        Ok(())
    }

    #[test]
    fn a_failing_program_is_an_error() {
        assert!(matches!(
            run("false", &[], SHORT),
            Err(HostError::Command { .. })
        ));
    }
}
