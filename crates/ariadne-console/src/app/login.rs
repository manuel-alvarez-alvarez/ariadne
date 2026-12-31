//! The login that a session waits for (acp-runtime): the methods of the agent,
//! the retry, and why the last attempt failed. The view is at the end of the
//! transcript while the session state holds a login
//! (sessions-terminals-and-logs, "Login view").

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use ariadne_api::events::AgentEventDto;
use ariadne_api::trajectory::{LoginMethodKind, SessionLoginDto};

use super::{Action, App, Choice};

/// How many ticks pass between two reads of the login report: about a second.
const REPORT_TICKS: usize = 8;

/// The newest report that a session needs a login: the id of its event, and
/// the reason the agent gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginReport {
    pub id: String,
    pub reason: String,
}

/// The newest report among `events`, which are newest first, of the login
/// that is still open: none from before a resolved login.
pub fn login_report(events: &[AgentEventDto]) -> Option<LoginReport> {
    let event = events
        .iter()
        .take_while(|event| event.kind != "session.login_resolved")
        .find(|event| event.kind == "session.login_required")?;
    Some(LoginReport {
        id: event.id.clone(),
        reason: event.payload["reason"].as_str()?.to_string(),
    })
}

/// What the console holds about the login the session waits for.
#[derive(Debug, Default)]
pub(super) struct LoginView {
    /// The option that Enter starts.
    pub(super) picked: usize,
    pub(super) report: Option<LoginReport>,
    /// A request is on its way, or the agent works on it: the id of the
    /// report held when it was sent. A newer report ends it.
    pub(super) sent: Option<Option<String>>,
    /// The tick of the last read of the report.
    read_at: Option<usize>,
    reading: bool,
    /// The read under way started before the request was sent.
    stale: bool,
}

/// The method of each option, in the order drawn: each agent method, then
/// the retry, which names none. A terminal method is no option.
pub(super) fn options(login: &SessionLoginDto) -> Vec<Option<&str>> {
    login
        .methods
        .iter()
        .filter(|method| method.kind == LoginMethodKind::Agent)
        .map(|method| Some(method.id.as_str()))
        .chain([None])
        .collect()
}

impl App {
    /// The login the session waits for, if it waits for one.
    pub(super) fn login(&self) -> Option<&SessionLoginDto> {
        self.view.as_ref()?.session().login.as_ref()
    }

    /// Forget a login that is over, so the next one starts fresh.
    pub(super) fn settle_login(&mut self) {
        if self.login().is_none() {
            self.login = LoginView::default();
        }
    }

    /// Whether to read the login report now.
    pub(super) fn wants_login_report(&mut self) -> bool {
        let due = self
            .login
            .read_at
            .is_none_or(|at| self.tick.wrapping_sub(at) >= REPORT_TICKS);
        if self.login().is_none() || self.login.reading || !due {
            return false;
        }
        self.login.reading = true;
        self.login.read_at = Some(self.tick);
        true
    }

    /// A read of the login report ended. A failed read keeps the report
    /// held, and the next one tries again.
    pub(super) fn login_report_read(&mut self, read: Result<Option<LoginReport>, String>) {
        self.login.reading = false;
        let stale = std::mem::take(&mut self.login.stale);
        let Ok(Some(report)) = read else {
            return;
        };
        if self.login().is_none() {
            return;
        }
        match &self.login.sent {
            // With no report held, it says what held before the request.
            Some(None) if stale => self.login.sent = Some(Some(report.id.clone())),
            Some(before) if before.as_deref() != Some(report.id.as_str()) => {
                self.login.sent = None;
            }
            _ => {}
        }
        self.login.report = Some(report);
    }

    /// The daemon accepted a request.
    pub(super) fn login_sent(&mut self) {
        self.login.sent = Some(self.login.report.as_ref().map(|report| report.id.clone()));
        self.login.stale = self.login.reading;
    }

    /// The request for the option at `at`.
    pub(super) fn login_pick(&mut self, at: usize) -> Action {
        let Some(method) = self
            .login()
            .and_then(|login| options(login).get(at).map(|id| id.map(str::to_string)))
        else {
            return Action::None;
        };
        self.login.picked = at;
        Action::Login(method)
    }

    /// The keys of the login view, while the box is empty. `None` where the
    /// key is not one of them.
    pub(super) fn login_key(&mut self, key: KeyEvent) -> Option<Action> {
        let count = options(self.login()?).len();
        // An open question that has the keys keeps them, also while its
        // form is read.
        if self.question_has_keys()
            || !self.input.is_empty()
            || key
                .modifiers
                .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT | KeyModifiers::CONTROL)
            || !matches!(
                key.code,
                KeyCode::Up | KeyCode::Down | KeyCode::Char('1'..='9') | KeyCode::Enter
            )
        {
            return None;
        }
        // As for a permission, a key acts only on an option in view.
        let picked = self.login.picked.min(count - 1);
        if !self.login_option_visible(picked) {
            self.unfold.replace(None);
            self.follow();
            return Some(Action::None);
        }
        Some(match key.code {
            KeyCode::Up => {
                self.login.picked = picked.saturating_sub(1);
                Action::None
            }
            KeyCode::Down => {
                self.login.picked = (picked + 1).min(count - 1);
                Action::None
            }
            KeyCode::Char(digit) => {
                let at = digit as usize - '1' as usize;
                if at < count {
                    self.login.picked = at;
                }
                Action::None
            }
            _ => self.login_pick(picked),
        })
    }

    /// Whether the last draw showed the option at `at`. The sign of new
    /// lines covers the last row.
    fn login_option_visible(&self, at: usize) -> bool {
        let layout = self.layout.borrow();
        let rows = usize::from(layout.area.height) - usize::from(layout.sign.is_some());
        let option = Some(Choice::Login(at));
        layout
            .choices
            .iter()
            .skip(layout.top)
            .take(rows)
            .any(|choice| *choice == option)
    }
}
