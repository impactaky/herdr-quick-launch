use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use herdr_quick_launch::{
    config::{Models, Palette},
    launch::{self, Host, Result, Selection},
    ui::{Action, App, Geometry, Workspace},
};
use ratatui::{Terminal, backend::TestBackend, layout::Rect, style::Color};
use serde_json::{Value, json};
fn app() -> App {
    let models: Models = toml::from_str(include_str!("../models.toml")).unwrap();
    App::new(
        std::env::temp_dir().to_string_lossy().into(),
        models,
        Selection {
            kind: "claude".into(),
            model: "opus".into(),
            effort: "high".into(),
        },
        Palette::from_toml("[theme]\nname='one-dark'").unwrap(),
    )
}
const AREA: Rect = Rect::new(0, 0, 76, 17);
fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn click(x: u16, y: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    })
}
fn screen_text(terminal: &Terminal<TestBackend>) -> String {
    use unicode_width::UnicodeWidthStr;
    let b = terminal.backend().buffer();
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
fn render(app: &mut App, area: Rect) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    terminal
}
#[derive(Default)]
struct HostLog(Vec<Vec<String>>);
impl Host for HostLog {
    fn call(&mut self, args: &[String]) -> Result<Value> {
        self.0.push(args.to_vec());
        Ok(match args[0].as_str() {
            "workspace" | "tab" => json!({"root_pane":{"pane_id":"w2:p1"}}),
            "pane" => json!({"process_info":{"shell_pid":1,"foreground_processes":[{"pid":1}]}}),
            _ => json!({}),
        })
    }
}
fn dispatch(app: &mut App, event: Event, host: &mut HostLog) -> Action {
    let action = app.event(event, AREA);
    if action == Action::Launch {
        launch::launch(&app.request(), host).unwrap();
    }
    action
}
#[test]
fn cancel_and_whitespace_enter_never_call_host() {
    for prompt in ["", " \n　\t "] {
        let mut a = app();
        a.editor.insert(prompt);
        let mut host = HostLog::default();
        assert_eq!(
            dispatch(&mut a, key(KeyCode::Enter), &mut host),
            Action::Continue
        );
        assert_eq!(
            dispatch(&mut a, key(KeyCode::Esc), &mut host),
            Action::Cancel
        );
        assert!(host.0.is_empty());
    }
}
#[test]
fn enter_on_every_dropdown_opens_and_selects_without_launching() {
    let mut a = app();
    a.editor.insert("README の誤字を探して");
    let mut host = HostLog::default();
    for focus in 1..=4 {
        a.focus = focus;
        assert_eq!(
            dispatch(&mut a, key(KeyCode::Enter), &mut host),
            Action::Continue
        );
        assert!(a.menu.is_some());
        assert_eq!(
            dispatch(&mut a, key(KeyCode::Enter), &mut host),
            Action::Continue
        );
        assert!(a.menu.is_none());
    }
    assert!(host.0.is_empty());
}
#[test]
fn mouse_opens_selects_fields_and_launches_and_cancels() {
    let mut a = app();
    a.editor.insert("README の誤字を探して");
    let g = Geometry::new(AREA);
    let mut host = HostLog::default();
    assert_eq!(
        dispatch(&mut a, click(g.fields[0].x + 12, g.fields[0].y), &mut host),
        Action::Continue
    );
    assert!(a.menu.is_some());
    dispatch(
        &mut a,
        click(g.fields[0].x + 12, g.fields[0].y + 3),
        &mut host,
    );
    assert_eq!(a.selection.kind, "codex");
    assert!(a.menu.is_none());
    dispatch(&mut a, click(g.prompt.x + 1, g.prompt.y + 1), &mut host);
    assert_eq!(a.focus, 0);
    assert_eq!(
        dispatch(&mut a, click(g.launch.x + 3, g.launch.y), &mut host),
        Action::Launch
    );
    assert_eq!(host.0.last().unwrap()[1], "prompt");
    let mut host = HostLog::default();
    assert_eq!(
        dispatch(&mut a, click(g.cancel.x + 3, g.cancel.y), &mut host),
        Action::Cancel
    );
    assert!(host.0.is_empty());
}
#[test]
fn dropdown_has_opaque_background_and_complete_border_over_fields() {
    let mut a = app();
    a.focus = 2;
    a.event(key(KeyCode::Enter), AREA);
    let t = render(&mut a, AREA);
    let b = t.backend().buffer();
    let f = Geometry::new(AREA).fields[1];
    assert_eq!(b[(f.x + 9, f.y + 1)].symbol(), "┌");
    assert_eq!(b[(f.x + 9, f.y + 5)].symbol(), "└");
    assert_eq!(b[(f.x + 10, f.y + 3)].bg, a.palette.menu);
    assert_ne!(b[(f.x + 10, f.y + 3)].bg, b[(0, 0)].bg);
}
#[test]
fn every_control_is_visible_at_140_by_40_seventy_by_fifty_percent() {
    // Herdr excludes its sidebar/tab bar, popup border, and one gutter column.
    for area in [Rect::new(0, 0, 95, 18), AREA, Rect::new(0, 0, 69, 17)] {
        let mut a = app();
        let t = render(&mut a, area);
        let b = t.backend().buffer();
        let text = screen_text(&t);
        for label in [
            "Quick Launch",
            "Prompt",
            "Agent",
            "Model",
            "Effort",
            "入れ先",
            "新規 workspace",
            "Launch",
            "Cancel",
            "[Suggest]",
        ] {
            assert!(text.contains(label), "missing {label} at {area:?}");
        }
        // Wide glyph continuation cells are skipped by ratatui's backend.
        use unicode_width::UnicodeWidthStr;
        for y in 0..area.height {
            let mut x = 0;
            while x < area.width {
                let cell = &b[(x, y)];
                assert_eq!(cell.bg, Color::Rgb(40, 44, 52), "background at ({x},{y})");
                x += cell.symbol().width().max(1) as u16;
            }
        }
    }
}
#[test]
fn japanese_cursor_wrap_and_mouse_position_use_cell_width() {
    let mut a = app();
    a.editor.insert("日A本B");
    let mut t = render(&mut a, AREA);
    let g = Geometry::new(AREA);
    let p = g.prompt;
    use ratatui::backend::Backend;
    let cursor = t.backend_mut().get_cursor_position().unwrap();
    assert_eq!((cursor.x, cursor.y), (p.x + 1 + 6, p.y + 1));
    assert_eq!(t.backend().buffer()[(p.x + 1, p.y + 1)].symbol(), "日");
    assert_eq!(t.backend().buffer()[(p.x + 3, p.y + 1)].symbol(), "A");
    a.event(click(p.x + 4, p.y + 1), AREA);
    assert_eq!(a.editor.cursor, "日A".len());
    a.editor.text = "日".repeat(37);
    a.editor.cursor = a.editor.text.len();
    let mut t = render(&mut a, AREA);
    let cursor = t.backend_mut().get_cursor_position().unwrap();
    assert_eq!((cursor.x, cursor.y), (p.x + 3, p.y + 2));
}
#[test]
fn newline_paste_and_grapheme_deletion_preserve_prompt() {
    let mut a = app();
    a.editor.insert("日e\u{301}");
    a.event(key(KeyCode::Backspace), AREA);
    assert_eq!(a.editor.text, "日");
    a.event(
        Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL)),
        AREA,
    );
    a.event(Event::Paste("本\r\nABC".into()), AREA);
    assert_eq!(a.editor.text, "日\n本\nABC");
    assert_eq!(a.event(key(KeyCode::Enter), AREA), Action::Launch);
}
#[test]
fn agent_change_refreshes_model_and_effort_and_workspace_selection_keeps_id() {
    let mut a = app();
    a.selection.effort = "max".into();
    a.focus = 1;
    for code in [KeyCode::Enter, KeyCode::Down, KeyCode::Enter] {
        a.event(key(code), AREA);
    }
    assert_eq!(a.selection.kind, "codex");
    assert_eq!(a.selection.model, a.models.codex[0]);
    assert_eq!(a.selection.effort, "high");
    a.workspaces = (0..20)
        .map(|i| Workspace {
            workspace_id: format!("w{i}"),
            label: format!("space {i}"),
            worktree: None,
            focused: false,
        })
        .collect();
    a.focus = 4;
    for code in [KeyCode::Enter, KeyCode::End] {
        a.event(key(code), AREA);
    }
    let t = render(&mut a, AREA);
    assert!(
        t.backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .contains("space 19")
    );
    a.event(key(KeyCode::Enter), AREA);
    assert_eq!(a.request().workspace.as_deref(), Some("w19"));
}
#[test]
fn tab_and_shift_tab_move_focus_and_small_resize_does_not_panic() {
    let mut a = app();
    a.event(key(KeyCode::Tab), AREA);
    assert_eq!(a.focus, 1);
    a.event(key(KeyCode::BackTab), AREA);
    assert_eq!(a.focus, 0);
    a.event(key(KeyCode::BackTab), AREA);
    assert_eq!(a.focus, 7);
    for area in [Rect::new(0, 0, 8, 3), Rect::new(0, 0, 0, 0)] {
        render(&mut a, area);
    }
}
#[test]
fn theme_reads_herdr_presets_and_custom_background() {
    assert_eq!(
        Palette::from_toml("").unwrap().background,
        Color::Rgb(24, 24, 37)
    );
    assert_eq!(
        Palette::from_toml("[theme]\nname='one_dark'")
            .unwrap()
            .background,
        Color::Rgb(40, 44, 52)
    );
    assert_eq!(
        Palette::from_toml("[theme.custom]\npanel_bg='#123456'")
            .unwrap()
            .background,
        Color::Rgb(18, 52, 86)
    );
    assert_eq!(
        Palette::from_toml("[theme.custom]\npanel_bg='reset'")
            .unwrap()
            .background,
        Color::Reset
    );
}

#[test]
fn newline_at_right_edge_does_not_insert_a_visual_blank_row() {
    let mut a = app();
    a.editor.insert("日本\n語A");
    let wrapped = a.editor.wrap(4);
    assert_eq!(wrapped.cursor, (3, 1));
    assert_eq!(wrapped.glyphs.iter().find(|g| g.text == "語").unwrap().y, 1);
    a.editor.text = "日本".into();
    a.editor.cursor = a.editor.text.len();
    assert_eq!(a.editor.wrap(4).cursor, (0, 1));
}
#[test]
fn pasted_tabs_are_preserved_and_drawn_as_spaces() {
    let mut a = app();
    a.event(Event::Paste("日\tA".into()), AREA);
    assert_eq!(a.request().prompt, "日\tA");
    let mut t = render(&mut a, AREA);
    use ratatui::backend::Backend;
    let p = Geometry::new(AREA).prompt;
    let cursor = t.backend_mut().get_cursor_position().unwrap();
    assert_eq!((cursor.x, cursor.y), (p.x + 6, p.y + 1));
    assert_eq!(t.backend().buffer()[(p.x + 5, p.y + 1)].symbol(), "A");
}
#[test]
fn focused_workspace_is_listed_first_and_marked_current() {
    let mut a = app();
    a.set_workspaces(
        serde_json::from_value(json!([
            {"workspace_id": "w1", "label": "alpha", "focused": false},
            {"workspace_id": "w2", "label": "beta", "focused": true},
            {"workspace_id": "w3", "label": "gamma"}
        ]))
        .unwrap(),
    );
    assert!(a.workspaces_loaded);
    let ids: Vec<_> = a
        .workspaces
        .iter()
        .map(|w| w.workspace_id.as_str())
        .collect();
    assert_eq!(ids, ["w2", "w1", "w3"]);
    assert_eq!(a.request().workspace, None);
    a.focus = 4;
    a.event(key(KeyCode::Enter), AREA);
    let menu = screen_text(&render(&mut a, AREA));
    assert!(menu.contains("beta (w2) · 現在"), "{menu}");
    for code in [KeyCode::Down, KeyCode::Enter] {
        a.event(key(code), AREA);
    }
    assert_eq!(a.request().workspace.as_deref(), Some("w2"));
    assert!(screen_text(&render(&mut a, AREA)).contains("beta · 現在"));
}
