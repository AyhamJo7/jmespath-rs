//! What the release scripts do with `subprocess`: `check_call(command, shell=True)` and
//! `check_output(...)`, with the `CalledProcessError` they raise.

use std::process::{Command, Stdio};

/// `subprocess.CalledProcessError`'s text for a command that exited with `code`.
pub fn called_process_error(command: &str, code: i32) -> String {
    format!("Command '{command}' returned non-zero exit status {code}.")
}

/// `check_call(command, shell=True)`: the command shares this process's streams.
pub fn check_call(command: &str) -> Result<(), String> {
    let status = Command::new("/bin/sh")
        .args(["-c", command])
        .status()
        .map_err(|e| e.to_string())?;
    match status.code() {
        Some(0) => Ok(()),
        code => Err(called_process_error(command, code.unwrap_or(-1))),
    }
}

/// `check_output(command, shell=True)`: its standard output; standard error passes through.
pub fn check_output(command: &str) -> Result<String, String> {
    let out = Command::new("/bin/sh")
        .args(["-c", command])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| e.to_string())?;
    match out.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        code => Err(called_process_error(command, code.unwrap_or(-1))),
    }
}
