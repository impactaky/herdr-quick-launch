use herdr_quick_launch::launch::{self, Host, Request, Result, Selection};
use serde_json::{Value, json};

#[derive(Default)]
struct Fake {
    calls: Vec<Vec<String>>,
    fail: Option<&'static str>,
    busy: usize,
    pauses: usize,
}
impl Host for Fake {
    fn call(&mut self, args: &[String]) -> Result<Value> {
        self.calls.push(args.to_vec());
        if self.fail == Some(args[..2].join(" ").as_str()) {
            return Err(format!("Herdr rejected {args:?}"));
        }
        Ok(match args[0].as_str() {
            "workspace" | "tab" => json!({"root_pane":{"pane_id":"w9:p2"}}),
            "pane" => {
                if self.busy > 0 {
                    self.busy -= 1;
                    json!({"process_info":{"shell_pid":42,"foreground_processes":[{"pid":99}]}})
                } else {
                    json!({"process_info":{"shell_pid":42,"foreground_processes":[{"pid":42}]}})
                }
            }
            _ => json!({}),
        })
    }
    fn pause(&mut self) {
        self.pauses += 1;
    }
}
fn request() -> Request {
    Request {
        cwd: std::env::temp_dir().to_string_lossy().into(),
        prompt: "README の誤字を探して".into(),
        selection: Selection {
            kind: "claude".into(),
            model: "opus".into(),
            effort: "high".into(),
        },
        workspace: None,
    }
}
fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

#[test]
fn basic_scenario_preserves_cwd_prompt_and_focus_and_waits_for_shell() {
    let r = request();
    let mut host = Fake {
        busy: 1,
        ..Default::default()
    };
    launch::launch(&r, &mut host).unwrap();
    assert_eq!(
        host.calls[0],
        strings(&[
            "workspace",
            "create",
            "--cwd",
            &r.cwd,
            "--label",
            "Quick Launch",
            "--env",
            "CODEX_THREAD_ID=",
            "--no-focus"
        ])
    );
    assert_eq!(
        host.calls[1],
        strings(&["pane", "process-info", "--pane", "w9:p2"])
    );
    assert_eq!(host.calls[1], host.calls[2]);
    assert_eq!(host.pauses, 1);
    let start = &host.calls[3];
    assert_eq!(&start[..2], strings(&["agent", "start"]));
    assert!(start[2].starts_with("ql-"));
    assert_eq!(
        &start[3..],
        strings(&[
            "--kind",
            "claude",
            "--pane",
            "w9:p2",
            "--timeout",
            "60000",
            "--",
            "--model",
            "opus",
            "--effort",
            "high"
        ])
    );
    assert_eq!(
        host.calls[4],
        strings(&[
            "agent",
            "wait",
            "w9:p2",
            "--until",
            "idle",
            "--until",
            "done",
            "--timeout",
            "60000"
        ])
    );
    assert_eq!(
        host.calls[5],
        strings(&["agent", "prompt", "w9:p2", &r.prompt])
    );
    assert_eq!(host.calls.len(), 6);
}
#[test]
fn existing_workspace_gets_a_new_tab_at_fixed_cwd() {
    let mut r = request();
    r.workspace = Some("w7".into());
    let mut host = Fake::default();
    launch::launch(&r, &mut host).unwrap();
    assert_eq!(
        host.calls[0],
        strings(&[
            "tab",
            "create",
            "--workspace",
            "w7",
            "--cwd",
            &r.cwd,
            "--label",
            "Quick Launch",
            "--env",
            "CODEX_THREAD_ID=",
            "--no-focus"
        ])
    );
    assert!(!host.calls.iter().any(|c| c[0] == "workspace"));
    assert_eq!(
        host.calls.last().unwrap(),
        &strings(&["agent", "prompt", "w9:p2", &r.prompt])
    );
}
#[test]
fn codex_effort_is_a_single_literal_argument() {
    let mut r = request();
    r.selection = Selection {
        kind: "codex".into(),
        model: "gpt-6.1-sol".into(),
        effort: "xhigh".into(),
    };
    let mut host = Fake::default();
    launch::launch(&r, &mut host).unwrap();
    assert_eq!(
        &host.calls[2][10..],
        strings(&[
            "--no-daemon",
            "--model",
            "gpt-6.1-sol",
            "-c",
            "model_reasoning_effort=\"xhigh\""
        ])
    );
}
#[test]
fn invalid_effort_is_rejected_before_creation() {
    for (kind, effort) in [("claude", "xhigh"), ("codex", "max"), ("claude", "HIGH")] {
        let mut r = request();
        r.selection.kind = kind.into();
        r.selection.effort = effort.into();
        assert!(r.validate().is_err());
        let mut host = Fake::default();
        assert!(launch::launch(&r, &mut host).is_err());
        assert_eq!(host.calls.len(), 1);
        assert_eq!(&host.calls[0][..2], strings(&["notification", "show"]));
    }
}
#[test]
fn failure_notifies_once_with_safe_stage_and_never_retries_delivery() {
    for (failure, message) in [
        ("workspace create", "Could not create workspace"),
        ("pane process-info", "Could not check shell readiness"),
        ("agent start", "Could not start agent"),
        ("agent wait", "Could not wait for agent readiness"),
        ("agent prompt", "Could not send prompt"),
    ] {
        let mut r = request();
        r.prompt = "README の誤字を探して\n全文は $HOME `literal` \"quoted\"\n終わり".into();
        let mut host = Fake {
            fail: Some(failure),
            ..Default::default()
        };
        assert!(launch::launch(&r, &mut host).is_err());
        let notes: Vec<_> = host
            .calls
            .iter()
            .filter(|c| c[0] == "notification")
            .collect();
        assert_eq!(notes.len(), 1);
        assert_eq!(
            notes[0],
            &strings(&[
                "notification",
                "show",
                "Quick Launch failed",
                "--body",
                message
            ])
        );
        let prompts = host
            .calls
            .iter()
            .filter(|c| c[..2] == ["agent", "prompt"])
            .count();
        assert_eq!(prompts, usize::from(failure == "agent prompt"));
    }
}
#[test]
fn shell_timeout_does_not_start_agent() {
    let mut host = Fake {
        busy: 60,
        ..Default::default()
    };
    assert!(launch::launch(&request(), &mut host).is_err());
    assert!(!host.calls.iter().any(|c| c[0] == "agent"));
    assert_eq!(
        host.calls.iter().filter(|c| c[0] == "notification").count(),
        1
    );
}
