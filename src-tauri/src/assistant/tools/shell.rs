use std::time::Duration;

use rig::tool::Tool;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
pub(crate) struct ShellArgs {
    command: String,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ShellError {
    #[error("failed to run command: {0}")]
    Spawn(String),
    #[error("command timed out after {0}s")]
    Timeout(u64),
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    #[error("no read-only sandbox is available for shell commands on this platform")]
    Unsupported,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ShellTool {
    timeout: Duration,
}

impl Default for ShellTool {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(300),
        }
    }
}

impl Tool for ShellTool {
    const NAME: &'static str = "shell";

    type Args = ShellArgs;
    type Output = Value;
    type Error = ShellError;

    fn description(&self) -> String {
        "Run a shell command safely. No disk writes and no network access.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "Shell command line to execute read-only.",
                },
            },
            "required": ["command"],
            "additionalProperties": false,
        })
    }

    fn annotations(&self) -> rig::completion::ToolAnnotations {
        rig::completion::ToolAnnotations::default()
            .with_title("Shell (read-only)")
            .with_read_only(true)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut rig::tool::ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        log::info!("Shell tool invoked: {args:?}");
        if args.command.trim().is_empty() {
            return Err(ShellError::Spawn("empty command".into()));
        }

        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let mut cmd = sandbox_command(&args.command)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let mut cmd = sandbox_command(&args.command);

        let child = cmd
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| ShellError::Spawn(e.to_string()))?;

        let output = match tokio::time::timeout(self.timeout, child.wait_with_output()).await {
            Ok(Ok(out)) => out,
            Ok(Err(e)) => return Err(ShellError::Spawn(e.to_string())),
            Err(_) => return Err(ShellError::Timeout(self.timeout.as_secs())),
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        Ok(json!({
            "exit_code": output.status.code().unwrap_or(-1),
            "stdout": stdout,
            "stderr": stderr,
        }))
    }
}

#[cfg(target_os = "macos")]
fn sandbox_command(command: &str) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new("/usr/bin/sandbox-exec");
    cmd.arg("-p")
        .arg(concat!(
            "(version 1)\n",
            "(allow default)\n",
            "(deny file-write*)\n",
            "(allow file-write* (literal \"/dev/null\"))\n",
            "(deny network*)\n",
        ))
        .arg("/bin/sh")
        .arg("-c")
        .arg(command);
    cmd
}

#[cfg(target_os = "linux")]
fn sandbox_command(command: &str) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new("bwrap");
    cmd.arg("--ro-bind")
        .arg("/")
        .arg("/")
        .arg("--dev")
        .arg("/dev")
        .arg("--proc")
        .arg("/proc")
        .arg("--unshare-net")
        .arg("--die-with-parent")
        .arg("--")
        .arg("/bin/sh")
        .arg("-c")
        .arg(command);
    cmd
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn sandbox_command(_command: &str) -> Result<tokio::process::Command, ShellError> {
    Err(ShellError::Unsupported)
}
