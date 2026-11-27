use crate::pane::{Lifetime, kill_group};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub type Result<T> = std::result::Result<T, String>;

pub fn efforts(kind: &str) -> &'static [&'static str] {
    match kind {
        "claude" => &["low", "medium", "high", "max"],
        "codex" => &["none", "minimal", "low", "medium", "high", "xhigh"],
        _ => &[],
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Selection {
    pub kind: String,
    pub model: String,
    pub effort: String,
}

impl Selection {
    pub fn args(&self) -> Result<Vec<String>> {
        if !efforts(&self.kind).contains(&self.effort.as_str()) {
            return Err("Invalid agent or effort".into());
        }
        if self.model.trim().is_empty()
            || self.model.starts_with('-')
            || self.model.chars().any(char::is_control)
        {
            return Err("Invalid model".into());
        }
        Ok(if self.kind == "claude" {
            vec![
                "--model".into(),
                self.model.clone(),
                "--effort".into(),
                self.effort.clone(),
            ]
        } else {
            vec![
                "--no-daemon".into(),
                "--model".into(),
                self.model.clone(),
                "-c".into(),
                format!("model_reasoning_effort=\"{}\"", self.effort),
            ]
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Request {
    pub cwd: String,
    pub prompt: String,
    pub selection: Selection,
    pub workspace: Option<String>,
}

impl Request {
    pub fn validate(&self) -> Result<()> {
        self.selection.args()?;
        if self.prompt.trim().is_empty() {
            return Err("Write a prompt first".into());
        }
        if !Path::new(&self.cwd).is_absolute() || !Path::new(&self.cwd).is_dir() {
            return Err("cwd must be an existing absolute directory".into());
        }
        Ok(())
    }
}

pub trait Host {
    fn call(&mut self, args: &[String]) -> Result<Value>;
    fn pause(&mut self) {
        thread::sleep(Duration::from_millis(200));
    }
}

#[derive(Clone)]
pub struct CliHost {
    pub binary: std::ffi::OsString,
    pub lifetime: Option<Lifetime>,
}
impl Default for CliHost {
    fn default() -> Self {
        Self {
            binary: std::env::var_os("HERDR_BIN_PATH").unwrap_or_else(|| "herdr".into()),
            lifetime: None,
        }
    }
}
impl Host for CliHost {
    fn call(&mut self, args: &[String]) -> Result<Value> {
        let mut command = Command::new(&self.binary);
        command
            .args(args)
            .env_remove("CODEX_THREAD_ID")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match &self.lifetime {
            Some(lifetime) => lifetime.spawn(&mut command),
            None => command.spawn(),
        }
        .map_err(|e| e.to_string())?;
        // Drain both pipes while waiting, including large workspace lists and error output.
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let read = |mut stream: Box<dyn Read + Send>| {
            thread::spawn(move || {
                let mut bytes = Vec::new();
                stream.read_to_end(&mut bytes).map(|_| bytes)
            })
        };
        let out = read(Box::new(stdout));
        let err = read(Box::new(stderr));
        let start = Instant::now();
        let status = loop {
            if self.lifetime.as_ref().is_some_and(Lifetime::cancelled) {
                break Err("Plugin pane closed".into());
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) if start.elapsed() < Duration::from_secs(75) => {
                    thread::sleep(Duration::from_millis(10))
                }
                Ok(None) => break Err("Herdr command timed out".into()),
                Err(e) => break Err(e.to_string()),
            }
        };
        if self.lifetime.is_some() {
            kill_group(&child);
        } else if status.is_err() {
            let _ = child.kill();
        }
        let _ = child.wait();
        let output = out
            .join()
            .map_err(|_| "stdout reader failed")?
            .map_err(|e| e.to_string())?;
        let error = err
            .join()
            .map_err(|_| "stderr reader failed")?
            .map_err(|e| e.to_string())?;
        if !status?.success() {
            return Err(
                String::from_utf8_lossy(if error.is_empty() { &output } else { &error })
                    .trim()
                    .to_string(),
            );
        }
        let response: Value =
            serde_json::from_slice(&output).map_err(|e| format!("Invalid Herdr response: {e}"))?;
        response
            .get("result")
            .cloned()
            .ok_or_else(|| format!("Herdr returned no result: {response}"))
    }
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).into()).collect()
}
pub fn label(_prompt: &str) -> String {
    "Quick Launch".into()
}

// Errors from this function become notification text. Herdr responses can echo argv.
fn run(request: &Request, host: &mut impl Host) -> Result<()> {
    request.validate()?;
    let mut create = match &request.workspace {
        Some(id) => words(&["tab", "create", "--workspace", id]),
        None => words(&["workspace", "create"]),
    };
    create.extend(words(&[
        "--cwd",
        &request.cwd,
        "--label",
        &label(&request.prompt),
        "--env",
        "CODEX_THREAD_ID=",
        "--no-focus",
    ]));
    let result = host.call(&create).map_err(|_| match request.workspace {
        Some(_) => "Could not create tab",
        None => "Could not create workspace",
    })?;
    let pane = result["root_pane"]["pane_id"]
        .as_str()
        .ok_or("Missing created pane ID")?;
    let mut ready = false;
    for _ in 0..50 {
        let response = host
            .call(&words(&["pane", "process-info", "--pane", pane]))
            .map_err(|_| "Could not check shell readiness")?;
        let info = &response["process_info"];
        if let (Some(pid), Some(processes)) = (
            info["shell_pid"].as_u64(),
            info["foreground_processes"].as_array(),
        ) && processes.len() == 1
            && processes[0]["pid"].as_u64() == Some(pid)
        {
            ready = true;
            break;
        }
        host.pause();
    }
    if !ready {
        return Err("Shell readiness timed out".into());
    }
    let name = format!(
        "ql-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let mut start = words(&[
        "agent",
        "start",
        &name,
        "--kind",
        &request.selection.kind,
        "--pane",
        pane,
        "--timeout",
        "60000",
        "--",
    ]);
    start.extend(request.selection.args()?);
    host.call(&start).map_err(|_| "Could not start agent")?;
    host.call(&words(&[
        "agent",
        "wait",
        pane,
        "--until",
        "idle",
        "--until",
        "done",
        "--timeout",
        "60000",
    ]))
    .map_err(|_| "Could not wait for agent readiness")?;
    // Never retry: a failed response can follow successful delivery.
    host.call(&words(&["agent", "prompt", pane, &request.prompt]))
        .map_err(|_| "Could not send prompt")?;
    Ok(())
}

pub fn notify_failure(error: &str, host: &mut impl Host) -> Result<()> {
    let notification = host.call(&words(&[
        "notification",
        "show",
        "Quick Launch failed",
        "--body",
        error,
    ]));
    Err(match notification {
        Ok(_) => error.into(),
        Err(_) => format!("{error}; notification failed"),
    })
}

pub fn launch(request: &Request, host: &mut impl Host) -> Result<()> {
    match run(request, host) {
        Ok(()) => Ok(()),
        Err(error) => notify_failure(&error, host),
    }
}

pub fn open_plugin(host: &mut impl Host, pane: &str) -> Result<()> {
    let response = host
        .call(&words(&["pane", "get", pane]))
        .map_err(|_| "Could not inspect the invoking pane")?;
    let cwd = response["pane"]["foreground_cwd"]
        .as_str()
        .ok_or("Invoking pane has no live cwd")?;
    if !Path::new(cwd).is_absolute() || !Path::new(cwd).is_dir() {
        return Err("Invoking pane cwd must be an existing absolute directory".into());
    }
    host.call(&words(&[
        "plugin",
        "pane",
        "open",
        "--plugin",
        "herdr-quick-launch",
        "--entrypoint",
        "popup",
        "--cwd",
        cwd,
    ]))
    .map_err(|_| "Could not open Quick Launch")?;
    Ok(())
}
