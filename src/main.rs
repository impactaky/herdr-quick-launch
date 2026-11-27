use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use herdr_quick_launch::{
    config::{self, Models, Palette},
    launch::{self, CliHost, Host, Request, Result, Selection},
    pane::Lifetime,
    ui::{Action, App, Workspace},
};
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

fn save_selection(selection: &Selection, directory: &Path) -> Result<()> {
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let temporary = directory.join(format!("preferences-{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        serde_json::to_writer(&mut file, selection).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        fs::rename(&temporary, directory.join("preferences.json")).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(temporary);
    result
}

fn detach(request: &Request) -> Result<()> {
    request.validate()?;
    let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    command
        .arg("--worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Only async-signal-safe libc functions between fork and exec. The worker
    // has no controlling terminal and survives the popup PTY closing.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            if libc::signal(libc::SIGHUP, libc::SIG_IGN) == libc::SIG_ERR {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let result =
        serde_json::to_writer(child.stdin.take().unwrap(), request).map_err(|e| e.to_string());
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            DisableBracketedPaste,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        let _ = disable_raw_mode();
    }
}

fn popup(cwd: String, models: Models, palette: Palette, measure: bool, plugin: bool) -> Result<()> {
    let state = config::state_dir();
    let plugin_state = config::plugin_dir("HERDR_PLUGIN_STATE_DIR", plugin)?;
    let selection = models.selection(&state, plugin_state.as_deref())?;
    let write_state = plugin_state.as_deref().unwrap_or(&state);
    let background = plugin.then(Lifetime::default);
    let mut service = herdr_quick_launch::suggest::Service::new(models.suggest.clone());
    service.lifetime = background.clone();
    let service = Arc::new(Mutex::new(service));
    let background_host = CliHost {
        lifetime: background.clone(),
        ..CliHost::default()
    };
    let mut app = App::new(cwd, models, selection, palette);
    enable_raw_mode().map_err(|e| e.to_string())?;
    let _screen = Screen;
    // Popup chrome must match Herdr even when the invoking agent exports NO_COLOR.
    crossterm::style::force_color_output(true);
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )
    .map_err(|e| e.to_string())?;
    let mut terminal =
        Terminal::new(CrosstermBackend::new(io::stdout())).map_err(|e| e.to_string())?;
    terminal.draw(|f| app.draw(f)).map_err(|e| e.to_string())?;
    if measure {
        print!("\x1b]777;quick-launch-ready\x07");
        io::stdout().flush().map_err(|e| e.to_string())?;
        return Ok(());
    }
    // First frame never waits for the server, CLI startup, or shell initialization.
    let (sender, receiver) = mpsc::channel();
    let mut discovery_host = background_host.clone();
    let discovery = std::thread::spawn(move || {
        let result = discovery_host
            .call(&["workspace".into(), "list".into()])
            .and_then(|v| {
                serde_json::from_value::<Vec<Workspace>>(v["workspaces"].clone())
                    .map_err(|e| e.to_string())
            });
        let _ = sender.send(result);
    });
    let mut suggestion = None;
    let request = (|| -> Result<Option<Request>> {
        while !background.as_ref().is_some_and(Lifetime::cancelled) {
            let mut redraw = app.poll_suggestion();
            if let Ok(result) = receiver.try_recv() {
                match result {
                    Ok(workspaces) => {
                        app.workspaces = workspaces;
                        app.workspaces_loaded = true;
                    }
                    Err(error) if !plugin => {
                        app.message = format!("Workspace list unavailable: {error}")
                    }
                    Err(_) => app.message = "Workspace list unavailable".into(),
                }
                redraw = true;
            }
            if event::poll(Duration::from_millis(25)).map_err(|e| e.to_string())? {
                let size = terminal.size().map_err(|e| e.to_string())?;
                match app.event(
                    event::read().map_err(|e| e.to_string())?,
                    ratatui::layout::Rect::new(0, 0, size.width, size.height),
                ) {
                    Action::Cancel => return Ok(None),
                    Action::Launch => {
                        let request = app.request();
                        if plugin {
                            app.message = "Launching…".into();
                            terminal.draw(|f| app.draw(f)).map_err(|e| e.to_string())?;
                            return Ok(Some(request));
                        }
                        match save_selection(&request.selection, write_state)
                            .and_then(|()| detach(&request))
                        {
                            Ok(()) => return Ok(None),
                            Err(error) => app.message = format!("Could not launch: {error}"),
                        }
                    }
                    Action::Suggest => {
                        let service = Arc::clone(&service);
                        let mut host = background_host.clone();
                        let task = app.begin_suggestion(move |prompt, workspaces| {
                            service
                                .lock()
                                .map_err(|_| "Jev: 判定を開始できません")?
                                .suggest(&prompt, &workspaces, &mut host)
                        });
                        if task.is_some() {
                            suggestion = task;
                        }
                    }
                    Action::Continue => {}
                }
                redraw = true;
            }
            if redraw {
                terminal.draw(|f| app.draw(f)).map_err(|e| e.to_string())?;
            }
        }
        Ok(None)
    })();
    if let Some(background) = background {
        background.cancel();
        let _ = discovery.join();
        if let Some(task) = suggestion {
            let _ = task.join();
        }
    }
    if let Some(request) = request? {
        let lifetime = Lifetime::default();
        let mut host = CliHost {
            lifetime: Some(lifetime.clone()),
            ..CliHost::default()
        };
        let result = if lifetime.cancelled() {
            return Ok(());
        } else if save_selection(&request.selection, write_state).is_err() {
            launch::notify_failure("Could not save preferences", &mut host)
        } else {
            launch::launch(&request, &mut host)
        };
        if !lifetime.cancelled() {
            result?;
            let _ = host.call(&[
                "notification".into(),
                "show".into(),
                "Quick Launch complete".into(),
            ]);
        }
    }
    Ok(())
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut cwd, mut models, mut background) = (None, None, None);
    let (mut worker, mut measure, mut plugin, mut action) = (false, false, false, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cwd" => cwd = Some(args.next().ok_or("--cwd requires a path")?),
            "--models" => {
                models = Some(PathBuf::from(
                    args.next().ok_or("--models requires a path")?,
                ))
            }
            "--background" => {
                background = Some(config::parse_color(
                    &args.next().ok_or("--background requires a color")?,
                )?)
            }
            "--measure-startup" => measure = true,
            "--worker" => worker = true,
            "--plugin-pane" => plugin = true,
            "--plugin-open" => action = true,
            "--help" | "-h" => {
                println!(
                    "Quick Launch\n\nherdr-quick-launch --cwd <absolute-directory> [--models <models.toml>] [--background <color>]\n\n--measure-startup  Draw the real first frame, emit a measurement marker, and exit.\nEnter: launch / select; Ctrl+G: suggest destination; Ctrl+J: newline; Tab / Shift+Tab: focus; Esc: cancel."
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument: {arg}")),
        }
    }
    if action {
        let pane = std::env::var("HERDR_PANE_ID").map_err(|_| "Missing invoking pane ID")?;
        return launch::open_plugin(&mut CliHost::default(), &pane);
    }
    if worker {
        let mut bytes = Vec::new();
        io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let request: Request = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        return launch::launch(&request, &mut CliHost::default());
    }
    if plugin {
        Lifetime::watch_signals().map_err(|e| e.to_string())?;
    }
    let cwd = cwd.ok_or("--cwd is required (see --help)")?;
    if !Path::new(&cwd).is_absolute() || !Path::new(&cwd).is_dir() {
        return Err("cwd must be an existing absolute directory".into());
    }
    let mut palette = Palette::load()?;
    if let Some(background) = background {
        palette.background = background;
    }
    popup(
        cwd,
        Models::load(models.as_deref(), plugin)?,
        palette,
        measure,
        plugin,
    )
}
fn main() {
    if let Err(error) = run() {
        eprintln!("Quick Launch: {error}");
        std::process::exit(1);
    }
}
