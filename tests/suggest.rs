use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use herdr_quick_launch::{
    config::{Models, Palette},
    launch::{Host, Result, Selection},
    suggest::{self, Config, Service},
    ui::{Action, App, Geometry},
};
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const SECRET: &str = "FAKE-KEY-MUST-NOT-LEAK";
const AREA: Rect = Rect::new(0, 0, 95, 18);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "quick-launch-suggest-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct FakeHost;
impl Host for FakeHost {
    fn call(&mut self, args: &[String]) -> Result<Value> {
        assert_eq!(args, ["agent", "list"]);
        Ok(json!({"agents":[
            {"pane_id":"w1:p1","tokens":{"public_title":"公開 1"},"terminal_title":"PRIVATE"},
            {"pane_id":"w1:p2","tokens":{"public_title":"公開 2"}},
            {"pane_id":"w1:p3","tokens":{"public_title":"公開 3"}},
            {"pane_id":"w1:p4","tokens":{"public_title":"公開 4"}},
            {"pane_id":"w2:p1","tokens":{"public_title":"別の作業"}}
        ]}))
    }
}
fn app() -> App {
    let models: Models = toml::from_str(include_str!("../models.toml")).unwrap();
    let selection = Selection {
        kind: "claude".into(),
        model: "opus".into(),
        effort: "medium".into(),
    };
    let mut a = App::new(
        "/tmp".into(),
        models,
        selection,
        Palette::from_toml("[theme]\nname='one-dark'").unwrap(),
    );
    a.editor.insert("日本語の依頼\n全文を送る。\t続き");
    a.workspaces = serde_json::from_value(json!([
        {"workspace_id":"w1","label":"作業一","worktree":{"repo_name":"repo-one","checkout_path":"PRIVATE"}},
        {"workspace_id":"w2","label":"repo-two","worktree":{"repo_name":"repo-two"}}
    ])).unwrap();
    a.workspaces_loaded = true;
    a.workspace = 2;
    a
}
fn enter() -> Event {
    Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
}
fn suggest_key() -> Event {
    Event::Key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL))
}
fn screen(a: &mut App) -> String {
    let mut t = Terminal::new(TestBackend::new(AREA.width, AREA.height)).unwrap();
    t.draw(|f| a.draw(f)).unwrap();
    use unicode_width::UnicodeWidthStr;
    let b = t.backend().buffer();
    let mut text = String::new();
    for y in 0..b.area.height {
        let mut x = 0;
        while x < b.area.width {
            let symbol = b[(x, y)].symbol();
            text.push_str(symbol);
            x += symbol.width().max(1) as u16;
        }
        text.push('\n');
    }
    text
}
fn wait(a: &mut App) {
    let start = Instant::now();
    while !a.poll_suggestion() {
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(5));
    }
}
fn answer(choice: &str, confidence: Option<f64>) -> Value {
    let mut v = json!({"answers":{"destination":{"choice":choice,"probabilities":{"new":0.04,"w1":0.96,"w2":0.0}}}});
    if let Some(c) = confidence {
        v["answers"]["destination"]["confidence"] = json!(c);
    }
    v
}
// Only loopback HTTP; no real key command or Command Code access in these tests.
fn server(
    status: u16,
    body: Value,
    count: usize,
    delay: Duration,
) -> (
    String,
    mpsc::Receiver<(String, Value)>,
    thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}/systemone", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        for _ in 0..count {
            let start = Instant::now();
            let mut stream = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(start.elapsed() < Duration::from_secs(3));
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut bytes = vec![];
            let (header, length) = loop {
                let mut b = [0; 1024];
                let n = stream.read(&mut b).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&b[..n]);
                if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    let h = String::from_utf8(bytes[..i].to_vec()).unwrap();
                    let length = h
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length: ")
                                .map(|s| s.parse::<usize>().unwrap())
                        })
                        .unwrap();
                    break (h, (i + 4, length));
                }
            };
            while bytes.len() < length.0 + length.1 {
                let mut b = [0; 1024];
                let n = stream.read(&mut b).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&b[..n]);
            }
            tx.send((
                header,
                serde_json::from_slice(&bytes[length.0..length.0 + length.1]).unwrap(),
            ))
            .unwrap();
            thread::sleep(delay);
            let body = body.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (endpoint, rx, handle)
}
fn service(dir: &Temp, endpoint: String) -> Service {
    let script = dir.0.join("key.sh");
    fs::write(
        &script,
        format!(
            "printf x >> '{}'\nprintf '%s\\n' '{SECRET}'\n",
            dir.0.join("calls").display()
        ),
    )
    .unwrap();
    Service::new(Config {
        endpoint,
        key_command: vec!["sh".into(), script.to_string_lossy().into()],
        ..Config::default()
    })
}
fn start(a: &mut App, service: &Arc<Mutex<Service>>, event: Event) {
    if a.event(event, AREA) == Action::Suggest {
        let service = Arc::clone(service);
        a.begin_suggestion(move |p, w| service.lock().unwrap().suggest(&p, &w, &mut FakeHost));
    }
}
#[test]
fn explicit_mouse_and_key_request_shape_no_calls_before_click_and_key_cached() {
    let dir = Temp::new();
    let (endpoint, rx, server) = server(200, answer("w1", Some(0.96)), 2, Duration::ZERO);
    let service = Arc::new(Mutex::new(service(&dir, endpoint)));
    let mut a = app();
    let initial_selection = a.selection.clone();
    assert!(screen(&mut a).contains("[Suggest]"));
    a.event(Event::Paste("追加".into()), AREA);
    a.poll_suggestion();
    assert!(!dir.0.join("calls").exists());
    assert!(rx.try_recv().is_err());
    let g = Geometry::new(AREA);
    start(
        &mut a,
        &service,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: g.suggest.x + 1,
            row: g.suggest.y,
            modifiers: KeyModifiers::NONE,
        }),
    );
    assert!(screen(&mut a).contains("判定中…"));
    start(&mut a, &service, suggest_key()); // repeated press while pending must not send
    wait(&mut a);
    assert_eq!(a.workspace, 1);
    assert_eq!(a.selection, initial_selection);
    assert!(screen(&mut a).contains("auto 96%"));
    let (header, body) = rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(header.starts_with("POST /systemone HTTP/1.1"));
    assert!(header.contains(&format!("Authorization: Bearer {SECRET}")));
    assert!(!header.to_lowercase().contains("x-cmd-zdr"));
    assert_eq!(body["model"], "typesafe/jev");
    assert_eq!(body["state"], a.editor.text);
    let criteria = body["questions"]["destination"]["criteria"]
        .as_object()
        .unwrap();
    assert_eq!(criteria.len(), 3);
    assert!(criteria.contains_key("new"));
    assert_eq!(
        criteria["w1"],
        "label: 作業一 / repo: repo-one / 作業: 公開 1、公開 2、公開 3"
    );
    assert_eq!(criteria["w2"], "label: repo-two / 作業: 別の作業");
    assert!(!body.to_string().contains("PRIVATE"));
    start(&mut a, &service, suggest_key());
    wait(&mut a);
    rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(fs::read_to_string(dir.0.join("calls")).unwrap(), "x");
    assert!(rx.try_recv().is_err());
    assert!(!screen(&mut a).contains(SECRET));
    assert!(
        !serde_json::to_string(&a.request())
            .unwrap()
            .contains(SECRET)
    );
    server.join().unwrap();
}
#[test]
fn threshold_new_probability_fallback_and_manual_selection() {
    for (choice, confidence, expected) in [
        ("w1", Some(0.7), 1),
        ("w1", Some(0.41), 2),
        ("new", Some(0.95), 0),
        ("w1", None, 1),
    ] {
        let dir = Temp::new();
        let (endpoint, _rx, server) = server(200, answer(choice, confidence), 1, Duration::ZERO);
        // Keep receiver alive until HTTP request arrives.
        let mut service = service(&dir, endpoint);
        let mut a = app();
        a.begin_suggestion(move |p, w| service.suggest(&p, &w, &mut FakeHost));
        wait(&mut a);
        assert_eq!(a.workspace, expected, "{}", a.suggest_status);
        if confidence == Some(0.41) {
            assert!(a.suggest_status.contains("提案なし（最大 41% 作業一）"));
        }
        a.focus = 4;
        for code in [KeyCode::Enter, KeyCode::End, KeyCode::Enter] {
            a.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), AREA);
        }
        assert!(a.auto_confidence.is_none());
        a.focus = 0;
        assert_eq!(a.event(enter(), AREA), Action::Launch);
        assert_eq!(a.request().workspace.as_deref(), Some("w2"));
        server.join().unwrap();
    }
}
#[test]
fn key_failures_are_cached_redacted_and_launch_stays_available() {
    for script in [
        format!("echo '{SECRET}' >&2; exit 1"),
        format!("echo '{SECRET}'; sleep 1"),
        format!("printf '{SECRET}\\nsecond-line\\n'"),
    ] {
        let dir = Temp::new();
        let script = format!("printf x >> '{}'; {script}", dir.0.join("calls").display());
        let mut a = app();
        let mut service = Service::new(Config {
            key_command: vec!["sh".into(), "-c".into(), script],
            endpoint: "http://127.0.0.1:1".into(),
            ..Config::default()
        });
        service.timeout = Duration::from_millis(80);
        let service = Arc::new(Mutex::new(service));
        start(&mut a, &service, suggest_key());
        wait(&mut a);
        assert_eq!(a.workspace, 2);
        assert!(a.suggest_status.starts_with("Key command:"));
        start(&mut a, &service, suggest_key());
        wait(&mut a);
        assert_eq!(fs::read_to_string(dir.0.join("calls")).unwrap(), "x");
        assert!(!a.suggest_status.contains('\n'));
        assert!(!screen(&mut a).contains(SECRET));
        assert_eq!(a.event(enter(), AREA), Action::Launch);
    }
}
#[test]
fn http_errors_timeouts_and_bad_responses_are_redacted_and_keep_destination() {
    for (status, body, delay) in [
        (400, json!({"error":SECRET}), Duration::ZERO),
        (500, json!({"error":SECRET}), Duration::ZERO),
        (200, answer("w1", Some(0.96)), Duration::from_millis(200)),
        (
            200,
            json!({"answers":{"destination":{"choice":SECRET,"confidence":0.99}}}),
            Duration::ZERO,
        ),
    ] {
        let dir = Temp::new();
        let (endpoint, rx, server) = server(status, body, 1, delay);
        let mut service = service(&dir, endpoint);
        service.timeout = Duration::from_millis(100);
        let mut a = app();
        a.begin_suggestion(move |p, w| service.suggest(&p, &w, &mut FakeHost));
        wait(&mut a);
        assert_eq!(a.workspace, 2);
        assert!(!a.suggest_status.is_empty());
        if delay > Duration::ZERO {
            assert!(a.suggest_status.contains("時間切れ"));
        }
        assert!(!a.suggest_status.contains('\n'));
        assert!(!screen(&mut a).contains(SECRET));
        assert_eq!(a.event(enter(), AREA), Action::Launch);
        rx.recv_timeout(Duration::from_secs(1)).unwrap();
        server.join().unwrap();
    }
}
#[test]
fn enter_while_pending_discards_late_response() {
    let mut a = app();
    let (tx, rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    a.begin_suggestion(move |_, _| {
        rx.recv().unwrap();
        done_tx.send(()).unwrap();
        Ok(suggest::Decision {
            choice: "w1".into(),
            confidence: 0.99,
        })
    });
    assert_eq!(a.event(enter(), AREA), Action::Launch);
    assert_eq!(a.request().workspace.as_deref(), Some("w2"));
    tx.send(()).unwrap();
    done_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(!a.poll_suggestion());
    assert_eq!(a.workspace, 2);
    assert!(a.auto_confidence.is_none());
}
#[test]
fn config_defaults_overrides_and_validation() {
    let config: Models=toml::from_str("claude=['opus']\ncodex=['gpt']\n[suggest]\nkey_command=['custom-key','arg']\nendpoint='http://127.0.0.1:1234/test'\nmodel='fake'\nthreshold=0.8").unwrap();
    config.suggest.validate().unwrap();
    assert_eq!(config.suggest.model, "fake");
    assert_eq!(config.suggest.threshold, 0.8);
    let mut c = Config::default();
    c.threshold = 1.1;
    assert!(c.validate().is_err());
    c.threshold = 0.7;
    c.key_command.clear();
    assert!(c.validate().is_err());
}
