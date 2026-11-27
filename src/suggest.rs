//! Explicit, lazy destination suggestions. Secrets never enter UI/launch state.
use crate::{
    launch::{Host, Result},
    pane::{Lifetime, kill_group},
    ui::Workspace,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub key_command: Vec<String>,
    pub endpoint: String,
    pub model: String,
    pub threshold: f64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            key_command: vec!["herdr-quick-launch-key".into()],
            endpoint: "https://api.commandcode.ai/provider/v1/systemone".into(),
            model: "typesafe/jev".into(),
            threshold: 0.7,
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<()> {
        if self.key_command.is_empty() || self.key_command[0].is_empty() {
            return Err("suggest.key_command must contain a command".into());
        }
        if !self.threshold.is_finite() || !(0.0..=1.0).contains(&self.threshold) {
            return Err("suggest.threshold must be between 0 and 1".into());
        }
        if !(self.endpoint.starts_with("https://") || self.endpoint.starts_with("http://"))
            || self.endpoint.chars().any(char::is_control)
        {
            return Err("suggest.endpoint must be an HTTP(S) URL".into());
        }
        if self.model.trim().is_empty() {
            return Err("suggest.model is empty".into());
        }
        Ok(())
    }
}

pub struct Decision {
    pub choice: String,
    pub confidence: f64,
}

pub fn request(prompt: &str, workspaces: &[Workspace], agents: &Value, model: &str) -> Value {
    let mut criteria = serde_json::Map::new();
    criteria.insert(
        "new".into(),
        json!("新しい workspace を作る。どの既存の作業とも関係が薄い依頼"),
    );
    for w in workspaces {
        let mut description = format!("label: {}", w.label);
        if let Some(repo) = w
            .worktree
            .as_ref()
            .map(|t| t.repo_name.as_str())
            .filter(|r| !r.is_empty() && *r != w.label)
        {
            description.push_str(&format!(" / repo: {repo}"));
        }
        let titles: Vec<&str> = agents["agents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| {
                a["pane_id"].as_str().and_then(|p| p.split(':').next())
                    == Some(w.workspace_id.as_str())
            })
            .filter_map(|a| a["tokens"]["public_title"].as_str())
            .filter(|t| !t.trim().is_empty())
            .take(3)
            .collect();
        if !titles.is_empty() {
            description.push_str(&format!(" / 作業: {}", titles.join("、")));
        }
        criteria.insert(w.workspace_id.clone(), json!(description));
    }
    json!({"model":model, "state":prompt, "questions":{"destination":{
        "type":"choice",
        "instructions":"開発者が新しく agent に渡す依頼（state）を、どの workspace で続けるのが適切かを選ぶ。各候補は既存の workspace の label・repo・中で動いている作業。依頼がその作業の続きや同じ対象についてのものなら、その workspace を選ぶ。どれとも関係が薄ければ new を選ぶ。",
        "criteria":criteria
    }}})
}

pub fn decision(response: &[u8], request: &Value) -> Result<Decision> {
    let value: Value = serde_json::from_slice(response).map_err(|_| "Jev: 不正な応答")?;
    let answer = &value["answers"]["destination"];
    let choice = answer["choice"].as_str().ok_or("Jev: 候補がありません")?;
    if request["questions"]["destination"]["criteria"]
        .get(choice)
        .is_none()
    {
        return Err("Jev: 不明な候補".into());
    }
    let confidence = answer["confidence"]
        .as_f64()
        .or_else(|| {
            answer["probabilities"]
                .as_object()?
                .values()
                .filter_map(Value::as_f64)
                .reduce(f64::max)
        })
        .filter(|p| p.is_finite() && (0.0..=1.0).contains(p))
        .ok_or("Jev: 不正な確からしさ")?;
    Ok(Decision {
        choice: choice.into(),
        confidence,
    })
}

// Drain stdout concurrently, bound the whole process, and kill descendants too
// (key commands may wrap op). Never propagate stderr, arguments, or response text.
fn run(
    command: &mut Command,
    input: Vec<u8>,
    timeout: Duration,
    name: &str,
    lifetime: Option<&Lifetime>,
) -> Result<Vec<u8>> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match lifetime {
        Some(lifetime) => lifetime.spawn(command),
        None => {
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            command.spawn()
        }
    }
    .map_err(|_| format!("{name}: 実行できません"))?;
    let mut stdin = child.stdin.take().unwrap();
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let mut stdout = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let start = Instant::now();
    let status = loop {
        if lifetime.is_some_and(Lifetime::cancelled) {
            break Err(format!("{name}: 中断しました"));
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(10)),
            _ => break Err(format!("{name}: 時間切れ")),
        }
    };
    // Also close inherited pipes in any descendants after the command exits.
    kill_group(&child);
    let _ = child.wait();
    let _ = writer.join();
    let bytes = reader.join().unwrap_or_default();
    let status = status?;
    if name == "Jev HTTP" && status.code() == Some(28) {
        return Err("Jev HTTP: 時間切れ".into());
    }
    if !status.success() {
        return Err(format!("{name}: 失敗"));
    }
    Ok(bytes)
}

pub struct Service {
    pub config: Config,
    key: Option<Result<String>>,
    pub timeout: Duration,
    pub lifetime: Option<Lifetime>,
}
impl Service {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            key: None,
            timeout: Duration::from_secs(5),
            lifetime: None,
        }
    }
    pub fn suggest(
        &mut self,
        prompt: &str,
        workspaces: &[Workspace],
        host: &mut impl Host,
    ) -> Result<Decision> {
        let key = self
            .key
            .get_or_insert_with(|| {
                let mut command = Command::new(&self.config.key_command[0]);
                command.args(&self.config.key_command[1..]);
                let bytes = run(
                    &mut command,
                    vec![],
                    self.timeout,
                    "Key command",
                    self.lifetime.as_ref(),
                )?;
                let text = String::from_utf8(bytes).map_err(|_| "Key command: 不正な出力")?;
                let key = text.trim_end_matches(['\r', '\n']);
                if key.is_empty() || key.chars().any(char::is_control) {
                    return Err("Key command: 1 行の key が必要です".into());
                }
                Ok(key.to_owned())
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let agents = host
            .call(&["agent".into(), "list".into()])
            .map_err(|_| "Agent list: 取得できません")?;
        let body = request(prompt, workspaces, &agents, &self.config.model);
        // curl config quoting is distinct from shell quoting. Everything sensitive
        // is sent through a pipe; -q disables user curlrc (including tracing).
        let quote = |s: &str| {
            format!(
                "\"{}\"",
                s.replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r")
            )
        };
        let config = format!(
            "url = {}\nheader = {}\nheader = \"Content-Type: application/json\"\ndata-binary = {}\n",
            quote(&self.config.endpoint),
            quote(&format!("Authorization: Bearer {key}")),
            quote(&body.to_string())
        );
        let bytes = run(
            Command::new("curl").args([
                "-q",
                "--silent",
                "--fail",
                "--proto",
                "=http,https",
                "--max-time",
                &self.timeout.as_secs_f64().to_string(),
                "--config",
                "-",
            ]),
            config.into_bytes(),
            self.timeout,
            "Jev HTTP",
            self.lifetime.as_ref(),
        )?;
        decision(&bytes, &body)
    }
}
