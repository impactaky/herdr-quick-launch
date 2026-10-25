use crate::{
    config::{Models, Palette},
    editor::Editor,
    launch::{Request, Selection, efforts},
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Modifier, Style},
    widgets::{Block, Borders, Clear, Paragraph},
};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Workspace {
    pub workspace_id: String,
    pub label: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Continue,
    Launch,
    Cancel,
}
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub prompt: Rect,
    pub fields: [Rect; 4],
    pub launch: Rect,
    pub cancel: Rect,
    pub help: Rect,
}
impl Geometry {
    pub fn new(area: Rect) -> Self {
        let x = area.x + 1;
        let width = area.width.saturating_sub(2);
        let row = |y, h| Rect::new(x, area.y + y, width, h);
        Self {
            prompt: row(1, 4),
            fields: [row(6, 1), row(8, 1), row(10, 1), row(12, 1)],
            launch: Rect::new(x, area.y + 14, 12, 1),
            cancel: Rect::new(x + 14, area.y + 14, 12, 1),
            help: row(16, 1),
        }
    }
}

pub struct App {
    pub editor: Editor,
    pub selection: Selection,
    pub workspace: usize,
    pub workspaces: Vec<Workspace>,
    pub models: Models,
    pub cwd: String,
    pub focus: usize,
    pub menu: Option<usize>,
    pub message: String,
    pub palette: Palette,
    pub prompt_scroll: usize,
}
impl App {
    pub fn new(cwd: String, models: Models, selection: Selection, palette: Palette) -> Self {
        Self {
            cwd,
            models,
            selection,
            palette,
            editor: Editor::default(),
            workspace: 0,
            workspaces: vec![],
            focus: 0,
            menu: None,
            message: String::new(),
            prompt_scroll: 0,
        }
    }
    pub fn request(&self) -> Request {
        Request {
            cwd: self.cwd.clone(),
            prompt: self.editor.text.clone(),
            selection: self.selection.clone(),
            workspace: self
                .workspace
                .checked_sub(1)
                .and_then(|i| self.workspaces.get(i))
                .map(|w| w.workspace_id.clone()),
        }
    }
    fn choices(&self) -> Vec<String> {
        match self.focus {
            1 => vec!["claude".into(), "codex".into()],
            2 => self.models.for_kind(&self.selection.kind).to_vec(),
            3 => efforts(&self.selection.kind)
                .iter()
                .map(|s| (*s).into())
                .collect(),
            4 => std::iter::once("新規 workspace".into())
                .chain(
                    self.workspaces
                        .iter()
                        .map(|w| format!("{} ({})", w.label, w.workspace_id)),
                )
                .collect(),
            _ => vec![],
        }
    }
    fn current(&self) -> usize {
        let value = match self.focus {
            1 => &self.selection.kind,
            2 => &self.selection.model,
            3 => &self.selection.effort,
            _ => return self.workspace,
        };
        self.choices().iter().position(|v| v == value).unwrap_or(0)
    }
    fn select(&mut self, i: usize) {
        let choices = self.choices();
        let Some(value) = choices.get(i) else {
            return;
        };
        match self.focus {
            1 => {
                self.selection.kind = value.clone();
                self.selection.model = self.models.for_kind(value)[0].clone();
                if !efforts(value).contains(&self.selection.effort.as_str()) {
                    self.selection.effort = "high".into();
                }
            }
            2 => self.selection.model = value.clone(),
            3 => self.selection.effort = value.clone(),
            4 => self.workspace = i,
            _ => {}
        }
        self.menu = None;
    }
    fn submit(&mut self) -> Action {
        match self.request().validate() {
            Ok(()) => Action::Launch,
            Err(error) => {
                self.message = error;
                Action::Continue
            }
        }
    }
    fn menu_rect(&self, area: Rect) -> (Rect, usize) {
        let rows = self
            .choices()
            .len()
            .min(6)
            .min(area.height.saturating_sub(2) as usize);
        let height = rows as u16 + 2;
        let field = Geometry::new(area).fields[self.focus - 1];
        let rect = Rect::new(
            field.x + 9,
            (field.y + 1).min(area.bottom().saturating_sub(height)),
            field.width.saturating_sub(9),
            height,
        );
        let offset = self
            .menu
            .unwrap_or(0)
            .saturating_sub(rows.saturating_sub(1));
        (rect, offset)
    }
    pub fn event(&mut self, event: Event, area: Rect) -> Action {
        let geo = Geometry::new(area);
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if key.code == KeyCode::Esc
                    || (key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL))
                {
                    return Action::Cancel;
                }
                if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
                    let backwards =
                        key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT);
                    self.focus = (self.focus + if backwards { 6 } else { 1 }) % 7;
                    self.menu = None;
                } else if let Some(selected) = self.menu {
                    let count = self.choices().len();
                    match key.code {
                        KeyCode::Enter => self.select(selected),
                        KeyCode::Up => self.menu = Some((selected + count - 1) % count),
                        KeyCode::Down => self.menu = Some((selected + 1) % count),
                        KeyCode::Home => self.menu = Some(0),
                        KeyCode::End => self.menu = Some(count - 1),
                        _ => {}
                    }
                } else if key.code == KeyCode::Enter {
                    match self.focus {
                        1..=4 => self.menu = Some(self.current()),
                        6 => return Action::Cancel,
                        _ => return self.submit(),
                    }
                } else if (1..=4).contains(&self.focus)
                    && matches!(key.code, KeyCode::Down | KeyCode::Char(' '))
                {
                    self.menu = Some(self.current());
                } else if self.focus == 0 {
                    self.editor.key(key, geo.prompt.width.saturating_sub(2));
                    self.message.clear();
                }
            }
            Event::Paste(text) if self.focus == 0 => {
                self.editor.insert(&text);
                self.message.clear();
            }
            Event::Mouse(mouse) => {
                if area.width < 32 || area.height < 17 {
                    return Action::Continue;
                }
                let point = Position::new(mouse.column, mouse.row);
                if let Some(selected) = self.menu {
                    let (rect, offset) = self.menu_rect(area);
                    if rect.contains(point) {
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left)
                                if mouse.row > rect.y && mouse.row < rect.bottom() - 1 =>
                            {
                                self.select(offset + (mouse.row - rect.y - 1) as usize)
                            }
                            MouseEventKind::ScrollDown => {
                                self.menu = Some((selected + 1).min(self.choices().len() - 1))
                            }
                            MouseEventKind::ScrollUp => {
                                self.menu = Some(selected.saturating_sub(1))
                            }
                            _ => {}
                        }
                        return Action::Continue;
                    }
                }
                if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    if geo.launch.contains(point) {
                        self.menu = None;
                        self.focus = 5;
                        return self.submit();
                    }
                    if geo.cancel.contains(point) {
                        return Action::Cancel;
                    }
                    if geo.prompt.contains(point) {
                        self.menu = None;
                        self.focus = 0;
                        self.editor.click(
                            geo.prompt.width - 2,
                            mouse.column.saturating_sub(geo.prompt.x + 1),
                            self.prompt_scroll
                                + mouse.row.saturating_sub(geo.prompt.y + 1) as usize,
                        );
                    } else if let Some(i) = geo.fields.iter().position(|r| r.contains(point)) {
                        let close = self.focus == i + 1 && self.menu.is_some();
                        self.focus = i + 1;
                        self.menu = if close { None } else { Some(self.current()) };
                    } else {
                        self.menu = None;
                    }
                }
            }
            _ => {}
        }
        Action::Continue
    }
    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let p = self.palette;
        let base = Style::default().fg(p.text).bg(p.background);
        frame.render_widget(Block::default().style(base), area);
        if area.width < 32 || area.height < 17 {
            frame.render_widget(
                Paragraph::new("Quick Launch: enlarge popup (32×17 minimum); Esc: cancel")
                    .style(base),
                area,
            );
            return;
        }
        let geo = Geometry::new(area);
        frame.render_widget(
            Paragraph::new("Quick Launch").style(base.fg(p.accent).add_modifier(Modifier::BOLD)),
            Rect::new(area.x + 1, area.y, area.width - 2, 1),
        );
        let border = if self.focus == 0 { p.accent } else { p.text };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Prompt ")
            .border_style(base.fg(border))
            .style(base);
        let inner = block.inner(geo.prompt);
        frame.render_widget(block, geo.prompt);
        let wrapped = self.editor.wrap(inner.width);
        self.prompt_scroll = wrapped
            .cursor
            .1
            .saturating_sub(inner.height.saturating_sub(1) as usize);
        for glyph in &wrapped.glyphs {
            if !matches!(glyph.text, "\n" | "\t")
                && glyph.y >= self.prompt_scroll
                && glyph.y < self.prompt_scroll + inner.height as usize
            {
                frame.buffer_mut().set_string(
                    inner.x + glyph.x,
                    inner.y + (glyph.y - self.prompt_scroll) as u16,
                    glyph.text,
                    base,
                );
            }
        }
        if self.focus == 0 && self.menu.is_none() {
            frame.set_cursor_position((
                inner.x + wrapped.cursor.0,
                inner.y + (wrapped.cursor.1 - self.prompt_scroll) as u16,
            ));
        }
        let into = self
            .workspace
            .checked_sub(1)
            .and_then(|i| self.workspaces.get(i))
            .map(|w| w.label.as_str())
            .unwrap_or("新規 workspace");
        for (i, (name, value)) in [
            ("Agent", self.selection.kind.as_str()),
            ("Model", self.selection.model.as_str()),
            ("Effort", self.selection.effort.as_str()),
            ("入れ先", into),
        ]
        .iter()
        .enumerate()
        {
            let row = geo.fields[i];
            frame.render_widget(
                Paragraph::new(*name).style(base),
                Rect::new(row.x, row.y, 8, 1),
            );
            let field = Rect::new(row.x + 9, row.y, row.width - 9, 1);
            let style = if self.focus == i + 1 {
                base.fg(p.accent).add_modifier(Modifier::BOLD)
            } else {
                base
            };
            frame.render_widget(Paragraph::new(format!("[ {value}")).style(style), field);
            frame.render_widget(
                Paragraph::new("▼ ]").style(style),
                Rect::new(field.right() - 3, field.y, 3, 1),
            );
        }
        for (label, rect, focus) in [("[ Launch ]", geo.launch, 5), ("[ Cancel ]", geo.cancel, 6)] {
            let style = if self.focus == focus {
                base.fg(p.background).bg(p.accent)
            } else {
                base.fg(p.accent)
            };
            frame.render_widget(Paragraph::new(label).style(style), rect);
        }
        let help = if self.message.is_empty() {
            "Enter: 決定  Ctrl+J: 改行  Tab: 次へ  Esc: 取消"
        } else {
            &self.message
        };
        frame.render_widget(Paragraph::new(help).style(base), geo.help);
        if let Some(selected) = self.menu {
            let (rect, offset) = self.menu_rect(area);
            let menu_style = base.bg(p.menu);
            frame.render_widget(Clear, rect);
            frame.render_widget(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(menu_style.fg(p.accent))
                    .style(menu_style),
                rect,
            );
            for (i, value) in self
                .choices()
                .iter()
                .enumerate()
                .skip(offset)
                .take(rect.height.saturating_sub(2) as usize)
            {
                let style = if i == selected {
                    base.fg(p.background).bg(p.accent)
                } else {
                    menu_style
                };
                frame.render_widget(
                    Paragraph::new(format!(" {value}")).style(style),
                    Rect::new(
                        rect.x + 1,
                        rect.y + 1 + (i - offset) as u16,
                        rect.width - 2,
                        1,
                    ),
                );
            }
        }
    }
}
