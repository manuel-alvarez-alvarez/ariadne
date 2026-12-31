//! The mode and the config options of the session (sessions-terminals-and-logs,
//! "Picker of modes and options"): the picker that `Ctrl-G` opens over the
//! screen, and the rows above the input that show each choice the agent has not
//! confirmed.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame as Draw;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Clear, Paragraph};

use ariadne_api::trajectory::{SessionChoiceDto, SessionStateDto};

use crate::theme::{DIM, FAIL, OPTION_IDLE, OPTION_PICKED, PICKED, QUESTION, WARNING};
use crate::wrap;

use super::{Action, App};

/// Where the open picker stands: on the list of the settings, or on the
/// values of the setting it opened.
pub(super) struct Picker {
    /// The setting whose values show, by its option id; `None` is the list.
    open: Option<Option<String>>,
    at: usize,
}

/// The mode or one config option, as the picker lists it.
struct Setting {
    /// None for the mode.
    option_id: Option<String>,
    name: String,
    current: Option<String>,
    /// Each value, as its id and its name.
    values: Vec<(String, String)>,
}

impl Setting {
    fn name_of(&self, value: &str) -> String {
        self.values
            .iter()
            .find(|(id, _)| id == value)
            .map_or_else(|| value.to_string(), |(_, name)| name.clone())
    }
}

/// The mode of the session first, then each config option that has values.
/// The mode is the option of category `mode` where the agent has one, else
/// its ACP session modes.
fn settings(session: &SessionStateDto) -> Vec<Setting> {
    let option_of = |option: &ariadne_api::trajectory::ConfigOptionDto| Setting {
        option_id: Some(option.id.clone()),
        name: option.name.clone(),
        current: option.current_value.clone(),
        values: option
            .values
            .iter()
            .map(|value| (value.value.clone(), value.name.clone()))
            .collect(),
    };
    let mode_option = session
        .config_options
        .iter()
        .find(|option| option.category.as_deref() == Some("mode"));
    let mode = match (mode_option, &session.mode) {
        (Some(option), modes) => Some(Setting {
            option_id: None,
            current: modes
                .as_ref()
                .and_then(|modes| modes.current_id.clone())
                .or_else(|| option.current_value.clone()),
            name: "Mode".into(),
            ..option_of(option)
        }),
        (None, Some(modes)) => Some(Setting {
            option_id: None,
            name: "Mode".into(),
            current: modes.current_id.clone(),
            values: modes
                .available
                .iter()
                .map(|mode| (mode.id.clone(), mode.name.clone()))
                .collect(),
        }),
        (None, None) => None,
    };
    mode.into_iter()
        .chain(
            session
                .config_options
                .iter()
                .filter(|option| option.category.as_deref() != Some("mode"))
                .map(option_of),
        )
        .filter(|setting| !setting.values.is_empty())
        .collect()
}

/// The choice of the setting `option_id` that waits or was refused.
fn choice_of<'a>(
    session: &'a SessionStateDto,
    option_id: Option<&str>,
) -> Option<&'a SessionChoiceDto> {
    session
        .choices
        .iter()
        .find(|choice| choice.option_id.as_deref() == option_id)
}

impl App {
    fn settings(&self) -> Vec<Setting> {
        match &self.view {
            Some(view) if !view.ended() => settings(view.session()),
            _ => Vec::new(),
        }
    }

    /// `Ctrl-G`: open the picker on the list of the settings, or close it.
    pub(super) fn toggle_settings(&mut self) {
        self.picker = match self.picker {
            None if !self.settings().is_empty() => Some(Picker { open: None, at: 0 }),
            _ => None,
        };
    }

    /// One key of the open picker. It takes every key until it closes.
    pub(super) fn settings_key(&mut self, key: KeyEvent) -> Action {
        let settings = self.settings();
        let Some(picker) = &mut self.picker else {
            return Action::None;
        };
        let open = picker
            .open
            .as_ref()
            .and_then(|id| settings.iter().find(|setting| setting.option_id == *id));
        let count = open.map_or(settings.len(), |setting| setting.values.len());
        picker.at = picker.at.min(count.saturating_sub(1));
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => picker.at = picker.at.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                picker.at = (picker.at + 1).min(count.saturating_sub(1));
            }
            KeyCode::Esc | KeyCode::Left => match open {
                Some(setting) => {
                    picker.at = settings
                        .iter()
                        .position(|held| held.option_id == setting.option_id)
                        .unwrap_or_default();
                    picker.open = None;
                }
                None => self.picker = None,
            },
            KeyCode::Enter | KeyCode::Right => match open {
                None => {
                    if let Some(setting) = settings.get(picker.at) {
                        picker.at = setting
                            .values
                            .iter()
                            .position(|(id, _)| Some(id) == setting.current.as_ref())
                            .unwrap_or_default();
                        picker.open = Some(setting.option_id.clone());
                    }
                }
                Some(setting) if key.code == KeyCode::Enter => {
                    let picked = setting.values.get(picker.at).map(|(id, _)| id.clone());
                    let option_id = setting.option_id.clone();
                    self.picker = None;
                    if let Some(value) = picked {
                        return Action::Choose { option_id, value };
                    }
                }
                Some(_) => {}
            },
            _ => {}
        }
        Action::None
    }

    /// One row for each choice the agent has not confirmed: a pending one,
    /// and a refused one with its reason beside the value that stays.
    pub(super) fn choice_lines(&self, width: usize) -> Vec<Line<'static>> {
        let Some(view) = self.view.as_ref().filter(|view| !view.ended()) else {
            return Vec::new();
        };
        let session = view.session();
        let settings = settings(session);
        session
            .choices
            .iter()
            .filter(|choice| !self.dismissed_choices.contains(&choice.id))
            .map(|choice| {
                let setting = settings
                    .iter()
                    .find(|setting| setting.option_id == choice.option_id);
                let name = setting.map_or_else(
                    || choice.option_id.clone().unwrap_or_else(|| "Mode".into()),
                    |setting| setting.name.clone(),
                );
                let named = |value: &str| {
                    setting.map_or_else(|| value.to_string(), |setting| setting.name_of(value))
                };
                let (mark, said, style) = match &choice.error {
                    None => (
                        "◇",
                        format!("{name} → {} · pending", named(&choice.value)),
                        WARNING,
                    ),
                    Some(reason) => {
                        let kept = setting
                            .and_then(|setting| setting.current.as_deref())
                            .map(|value| format!(", stays {}", named(value)))
                            .unwrap_or_default();
                        (
                            "✗",
                            format!(
                                "{name} → {} refused{kept}: {}",
                                named(&choice.value),
                                reason.split_whitespace().collect::<Vec<_>>().join(" ")
                            ),
                            FAIL,
                        )
                    }
                };
                Line::styled(wrap::clip(&format!(" {mark} {said}"), width), style)
            })
            .collect()
    }

    /// Escape puts the refused choices away, as it does the notices. Answers
    /// whether there was one.
    pub(super) fn dismiss_refused(&mut self) -> bool {
        let Some(view) = &self.view else {
            return false;
        };
        let before = self.dismissed_choices.len();
        self.dismissed_choices.extend(
            view.session()
                .choices
                .iter()
                .filter(|choice| choice.error.is_some())
                .map(|choice| choice.id.clone()),
        );
        self.dismissed_choices.len() > before
    }

    /// The picker over the screen, above its bottom row.
    pub(super) fn draw_settings(&self, frame: &mut Draw, area: Rect) {
        let Some(picker) = &self.picker else {
            return;
        };
        let Some(view) = &self.view else {
            return;
        };
        let session = view.session();
        let settings = self.settings();
        let open = picker
            .open
            .as_ref()
            .and_then(|id| settings.iter().find(|setting| setting.option_id == *id));
        let mut rows = Vec::new();
        let title = match open {
            None => {
                let named = settings
                    .iter()
                    .map(|setting| wrap::width(&setting.name))
                    .max()
                    .unwrap_or(0);
                for setting in &settings {
                    let current = setting
                        .current
                        .as_deref()
                        .map(|value| setting.name_of(value))
                        .unwrap_or_default();
                    let pad = " ".repeat(named - wrap::width(&setting.name) + 2);
                    let mut spans = vec![Span::raw(format!("{}{pad}{current}", setting.name))];
                    if let Some(choice) = choice_of(session, setting.option_id.as_deref())
                        && choice.error.is_none()
                    {
                        spans.push(Span::styled(
                            format!(" → {} · pending", setting.name_of(&choice.value)),
                            WARNING,
                        ));
                    }
                    rows.push(spans);
                }
                "Session settings · enter opens · esc closes".to_string()
            }
            Some(setting) => {
                let choice = choice_of(session, setting.option_id.as_deref())
                    .filter(|choice| choice.error.is_none());
                for (id, name) in &setting.values {
                    let mut spans = vec![Span::raw(name.clone())];
                    if setting.current.as_ref() == Some(id) {
                        spans.push(Span::styled(" · current", DIM));
                    }
                    if choice.is_some_and(|choice| choice.value == *id) {
                        spans.push(Span::styled(" · pending", WARNING));
                    }
                    rows.push(spans);
                }
                format!("{} · enter picks · esc goes back", setting.name)
            }
        };
        let over = Rect::new(area.x, area.y, area.width, area.height.saturating_sub(1));
        let room = usize::from(over.height.saturating_sub(1));
        let at = picker.at.min(rows.len().saturating_sub(1));
        let from = (at + 1).saturating_sub(room);
        let mut lines = vec![Line::styled(format!(" {title}"), QUESTION)];
        lines.extend(
            rows.into_iter()
                .enumerate()
                .skip(from)
                .take(room)
                .map(|(row, mut spans)| {
                    let mark = match row == at {
                        true => Span::styled(OPTION_PICKED, PICKED),
                        false => Span::raw(OPTION_IDLE),
                    };
                    spans.insert(0, mark);
                    Line::from(spans)
                }),
        );
        frame.render_widget(Clear, over);
        frame.render_widget(Paragraph::new(Text::from(lines)), over);
    }
}
