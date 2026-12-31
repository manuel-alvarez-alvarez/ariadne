//! The queued messages of the user (sessions-terminals-and-logs, "List of the
//! queued messages"): the list above the input box, the keys that change it,
//! and what a refused change reads again.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::Line;

use ariadne_api::trajectory::QueuedMessageDto;

use super::draw::prompt_line;
use super::{Action, App, Host, Zone, sends_now};
use crate::theme::{self, DIM, PICKED};
use crate::wrap;

/// The most messages the list shows at once.
const SHOWN: usize = 5;

/// The keys of the list, while it has them.
const KEYS_HINT: &str =
    "↑↓ select · enter edit · d remove · shift-↑↓ move · ctrl-s send now · esc back";

impl App {
    /// The messages that wait behind the running turn, in order.
    pub(super) fn queued(&self) -> &[QueuedMessageDto] {
        self.view
            .as_ref()
            .map_or(&[], |view| view.session().queued.as_slice())
    }

    /// Where the selected message stands.
    fn picked_at(&self) -> usize {
        let queued = self.queued();
        self.queue_pick
            .as_ref()
            .and_then(|(id, _)| queued.iter().position(|message| &message.id == id))
            // The one it named is gone: the one now in its place.
            .or_else(|| self.queue_pick.as_ref().map(|(_, at)| *at))
            .map_or(0, |at| at.min(queued.len().saturating_sub(1)))
    }

    fn pick_queued(&mut self, at: usize) {
        self.queue_pick = self
            .queued()
            .get(at)
            .map(|message| (message.id.clone(), at));
    }

    /// Keep the selection on a message the list holds, and give the keys back
    /// to the input once it holds none.
    pub(super) fn settle_queue(&mut self) {
        if self.queued().is_empty() {
            self.queue_pick = None;
            if self.zone == Zone::Queue {
                self.zone = Zone::Input;
            }
        } else if self.zone == Zone::Queue {
            self.pick_queued(self.picked_at());
        }
    }

    /// Give the keys to the list, where it holds a message.
    pub(super) fn focus_queue(&mut self) {
        if !self.queued().is_empty() {
            self.zone = Zone::Queue;
            self.pick_queued(0);
        }
    }

    /// The send of the first queued message: what the key that sends now does
    /// on an empty box. None goes while a question or a permission waits.
    pub(super) fn send_first_queued(&self) -> Action {
        if self.question().is_some() || self.permission().is_some() {
            return Action::None;
        }
        match self.queued().first() {
            Some(message) => Action::SendQueued(message.id.clone()),
            None => Action::None,
        }
    }

    pub(super) fn queue_key(&mut self, key: KeyEvent) -> Action {
        let at = self.picked_at();
        let Some(id) = self.queued().get(at).map(|message| message.id.clone()) else {
            self.zone = Zone::Input;
            return Action::None;
        };
        if sends_now(key) {
            return Action::SendQueued(id);
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Up if shift => return self.move_queued(id, at.checked_sub(1)),
            KeyCode::Down if shift => return self.move_queued(id, Some(at + 1)),
            KeyCode::Char('K') => return self.move_queued(id, at.checked_sub(1)),
            KeyCode::Char('J') => return self.move_queued(id, Some(at + 1)),
            KeyCode::Up | KeyCode::Char('k') => self.pick_queued(at.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => {
                self.pick_queued((at + 1).min(self.queued().len() - 1))
            }
            KeyCode::Enter | KeyCode::Char('e') => {
                self.zone = Zone::Input;
                return Action::EditQueued(id);
            }
            KeyCode::Delete | KeyCode::Backspace | KeyCode::Char('d') => {
                return Action::RemoveQueued(id);
            }
            KeyCode::Esc | KeyCode::Tab => self.zone = Zone::Input,
            _ => {}
        }
        Action::None
    }

    /// Ask for the message `id` at `to`, where that is a place in the list.
    fn move_queued(&mut self, id: String, to: Option<usize>) -> Action {
        match to.filter(|to| *to < self.queued().len()) {
            Some(position) => Action::MoveQueued { id, position },
            None => Action::None,
        }
    }

    /// Put a message taken back from the queue in the box, ahead of a draft.
    fn pulled(&mut self, text: &str) {
        self.input.pull(text);
        self.zone = Zone::Input;
        self.edited();
    }

    /// The rows above the input box: a row for each queued message, and one
    /// that says which keys change them.
    pub(super) fn queue_lines(&self, width: usize) -> Vec<Line<'static>> {
        let queued = self.queued();
        if queued.is_empty() {
            return Vec::new();
        }
        let focused = self.zone == Zone::Queue;
        let picked = self.picked_at();
        let first = match focused {
            true => (picked + 1).saturating_sub(SHOWN),
            false => 0,
        };
        let mut lines: Vec<_> = queued
            .iter()
            .enumerate()
            .skip(first)
            .take(SHOWN)
            .map(|(at, message)| {
                let here = focused && at == picked;
                let mark = if here { "❯" } else { " " };
                let row = format!(
                    "{mark} {} {}  {}",
                    theme::CALL_PENDING,
                    theme::QUEUED,
                    prompt_line(&message.text)
                );
                Line::styled(wrap::clip(&row, width), if here { PICKED } else { DIM })
            })
            .collect();
        let more = queued.len() - first - lines.len();
        let hint = match (focused, more) {
            (true, _) => KEYS_HINT.to_string(),
            (false, 0) => "ctrl-q to change the queue".to_string(),
            (false, more) => format!("{more} more · ctrl-q to change the queue"),
        };
        lines.push(Line::styled(wrap::clip(&format!("  {hint}"), width), DIM));
        lines
    }
}

/// Take a queued message out, for the user to remove or to edit.
pub(super) async fn remove<H: Host>(app: &mut App, host: &H, id: &str, edit: bool) {
    match host.remove_queued(id).await {
        Ok(removed) if edit => app.pulled(&removed.text),
        Ok(_) => {}
        Err(reason) => refused(app, host, &reason).await,
    }
}

/// Say why a change to the queue was refused, and read the list again: the
/// message the change named has gone out.
pub(super) async fn refused<H: Host>(app: &mut App, host: &H, reason: &str) {
    app.failed(reason);
    if let Ok(queued) = host.queued().await
        && let Some(view) = app.view.as_mut()
    {
        view.set_queued(queued);
        app.settle_queue();
    }
}

/// Whether `key` gives the list the keys.
pub(super) fn opens_queue(key: KeyEvent) -> bool {
    key.code == KeyCode::Char('q') && key.modifiers == KeyModifiers::CONTROL
}
