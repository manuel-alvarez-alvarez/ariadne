//! How the console looks: the colour of every kind of line, and the glyph and
//! marker that says what a line is before a word of it is read.
//!
//! Every style and every glyph of the console is named here, so that one place
//! holds the look and a change of it touches no drawing code.

use ratatui::style::{Color, Modifier, Style};

// The palette is semantic and has six roles. Each role is one of the
// sixteen colours of the terminal, so the terminal's own theme decides each
// hue, and a light and a dark theme both read. The daemon terminal route
// asks the terminal nothing, so the console cannot learn its background and
// paints no surface of its own (DESIGN.md, "Colour").
//
// - Accent: focus, the selection, the user's own voice and what a key acts on.
// - Active: work in progress.
// - Success: a done step and an added line.
// - Warning: something waits for a person, or is near a limit.
// - Error: a failure and a removed line.
// - Muted: routine operations and metadata.
//
// Identity comes from words and marks, never from a colour alone: a role
// colour is always next to a glyph or a word that says the same thing.

pub const ACCENT: Style = Style::new().fg(Color::Magenta);
pub const ACTIVE: Style = Style::new().fg(Color::Cyan);
pub const SUCCESS: Style = Style::new().fg(Color::Green);
/// A warning: a question waiting on a person, a context near its end.
pub const WARNING: Style = Style::new().fg(Color::Yellow);
pub const FAIL: Style = Style::new().fg(Color::Red).add_modifier(Modifier::BOLD);
pub const DIM: Style = Style::new().add_modifier(Modifier::DIM);

/// Background for prose supplied as untrusted data. Dim text does not read on
/// it, so it takes the dim away from the text it covers.
pub const UNTRUSTED: Style = Style::new()
    .bg(Color::DarkGray)
    .remove_modifier(Modifier::DIM);
/// The bar and the marks of what the user typed.
pub const USER: Style = ACCENT;
/// The text of a typed prompt: the terminal's own foreground, bold, so it
/// reads on a dark and a light theme alike. The bar and the marker carry the
/// user's colour.
pub const PROMPT: Style = Style::new().add_modifier(Modifier::BOLD);
/// A prompt the daemon sent: said to the agent on the user's behalf, not by
/// them, so its bar is the colour of information.
pub const DAEMON: Style = Style::new().fg(Color::Blue);
/// The icon of a kind of call: routine, so it is quiet. Its state mark
/// carries the colour.
pub const ICON: Style = DIM;
/// The question of a permission picker, and the option it is on.
pub const QUESTION: Style = Style::new().add_modifier(Modifier::BOLD);
pub const PICKED: Style = ACCENT.add_modifier(Modifier::BOLD);
/// The rules that frame the picker.
pub const FRAME: Style = Style::new().add_modifier(Modifier::DIM);
/// A tool's output body: the terminal's own foreground, not dimmed. A file's
/// contents, a compiler error and a failing test all land here, and it is
/// the text a reader most wants — dimming it would make it the hardest to
/// read.
pub const OUTPUT: Style = Style::new();
/// Markdown headings separate the parts of an agent answer. Weight, not
/// colour, marks them, so an answer reads as one document.
pub const HEADING: Style = Style::new().add_modifier(Modifier::BOLD.union(Modifier::UNDERLINED));
/// A table's header row: bold, and not underlined — the rule drawn under the
/// row is its line, and an underline would be a second.
pub const TABLE_HEADER: Style = Style::new().add_modifier(Modifier::BOLD);
/// Markdown code spans and blocks use one quiet, distinct colour, which no
/// state uses.
pub const CODE: Style = Style::new().fg(Color::Blue);
/// A fenced block in a language its grammar knows, coloured by what each
/// part of a line is. The eight ANSI colours alone, so the terminal's own
/// theme decides each hue; what is none of these is plain.
pub const CODE_COMMENT: Style = Style::new().add_modifier(Modifier::DIM);
pub const CODE_STRING: Style = Style::new().fg(Color::Green);
pub const CODE_KEYWORD: Style = Style::new().fg(Color::Magenta);
pub const CODE_NUMBER: Style = Style::new().fg(Color::Cyan);
pub const CODE_TYPE: Style = Style::new().fg(Color::Yellow);
pub const CODE_PLAIN: Style = Style::new();
/// Markdown structure is context, not the answer itself.
pub const MARK: Style = Style::new().add_modifier(Modifier::DIM);
/// The lines of a diff: added, removed, the hunk header, and the file header.
pub const ADDED: Style = SUCCESS;
pub const REMOVED: Style = Style::new().fg(Color::Red);
pub const HUNK: Style = Style::new().fg(Color::Cyan);
pub const FILE: Style = Style::new().add_modifier(Modifier::BOLD);

/// The frames of the spinner, one per tick while a turn runs.
pub const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// What stands between two items of the bottom row.
pub const SEPARATOR: &str = " · ";
/// The hint on the right of the bottom row: `?` opens the list of keys.
pub const KEYS_HINT: &str = "? keys";
/// The mark of a session waiting for a prompt, and of one that has ended.
pub const SESSION_IDLE: &str = "◉";
pub const SESSION_ENDED: &str = "■";

/// Where a block starts: what was typed, and what went wrong. A typed prompt
/// has the input box's glyph.
pub const USER_MARKER: &str = "❯ ";
/// The bar down the left edge of a prompt: what the user typed, and what the
/// daemon said for them. Its colour tells the two apart, and a prompt of the
/// daemon has its label too.
pub const PROMPT_BAR: &str = "▎";
/// One speaker of the transcript: the glyph and the label that head its
/// message, and the style of that head. A brief has no glyph: it is one
/// folded row. An answer of the agent has no actor at all: it reads as a
/// document.
pub struct Actor {
    pub label: &'static str,
    pub glyph: &'static str,
    pub style: Style,
}

pub const SYSTEM_ACTOR: Actor = Actor {
    label: "System instructions",
    glyph: "",
    style: DIM,
};
pub const USER_ACTOR: Actor = Actor {
    label: "User",
    glyph: PROMPT_BAR,
    style: USER,
};
pub const DEVELOPER_ACTOR: Actor = Actor {
    label: "Developer",
    glyph: PROMPT_BAR,
    style: DAEMON,
};
pub const QUESTION_ACTOR: Actor = Actor {
    label: "Question",
    glyph: WAITS,
    style: WARNING,
};

/// The mark of what waits for a person: an open question and a pending
/// permission.
pub const WAITS: &str = "◇";

/// The tag of a typed prompt the daemon has not taken yet.
pub const QUEUED: &str = "queued";
pub const ERROR_MARKER: &str = "✗ ";

/// The input box: its rule, first-row prompt, continued-row indent and hint.
pub const INPUT_RULE: &str = "─";
pub const INPUT_PROMPT: &str = "❯ ";
pub const INPUT_CONTINUATION: &str = "  ";
pub const INPUT_PLACEHOLDER: &str = "Tell the agent what to do";

/// How a call stands, at the head of its line. A call in progress has the
/// mark of a plan entry in progress; the agent's marker is another.
pub const CALL_DONE: &str = "✓";
pub const CALL_FAILED: &str = "✗";
pub const CALL_RUNNING: &str = "◐";
pub const CALL_PENDING: &str = "○";
/// A cancelled turn, step, or permission.
pub const CANCELLED: &str = "⊘";
/// The marks of a closed and an open item.
pub const FOLDED: &str = "▸ ";
pub const UNFOLDED: &str = "▾ ";
/// A used and a free cell of the meter of the context window.
pub const CONTEXT_USED: &str = "▰";
pub const CONTEXT_FREE: &str = "▱";
/// A boundary between turns in the transcript.
pub const TURN_DIVIDER: &str = "─";
/// A completed turn that stopped for a reason other than `end_turn`, such as
/// a refusal or the token limit.
pub const STOP_NOTE: &str = "⚠";

/// One glyph per ACP kind of call, so the eye tells a command from a read from
/// an edit before reading a word, and the glyph of a kind that is none of
/// them.
pub const KINDS: &[(&str, &str)] = &[
    ("execute", "$"),
    ("read", "≡"),
    ("edit", "✎"),
    ("delete", "⌫"),
    ("move", "→"),
    ("search", "⌕"),
    ("fetch", "⇣"),
    ("think", "∴"),
    ("switch_mode", "⇄"),
];

/// The glyph of a tool call whose kind is none of those of [`KINDS`].
const KIND_FALLBACK: &str = "⋄";

/// The glyph of a subagent, on its summary row.
pub const SUBAGENT: &str = "↳";

/// The glyph of a group of calls of more than one kind.
pub const GROUP: &str = "☰";

/// The glyph of a kind of call: its own, or the fallback.
pub fn kind_icon(kind: Option<&str>) -> &'static str {
    kind.and_then(|kind| KINDS.iter().find(|(name, _)| *name == kind))
        .map_or(KIND_FALLBACK, |(_, glyph)| glyph)
}

/// A plan entry: pending, in progress, and completed.
pub const PLAN_TODO: &str = "  ☐ ";
pub const PLAN_DOING: &str = "  ◐ ";
pub const PLAN_DONE: &str = "  ☑ ";

/// The picker of a permission question: the option it is on and the ones it
/// is not on.
pub const OPTION_PICKED: &str = "❯ ";
pub const OPTION_IDLE: &str = "  ";

/// Markdown marks, kept with the console's other visible vocabulary.
pub const RULE: &str = "─";
pub const QUOTE_BAR: &str = "│ ";
pub const CODE_CONTINUATION: &str = "↪";
pub const LIST_BULLETS: [&str; 3] = ["• ", "◦ ", "▪ "];
pub const TASK_DONE: &str = "☑ ";
pub const TASK_TODO: &str = "☐ ";

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mark the transcript draws, with what it means there. Two marks
    /// of one glyph must mean one thing: a done entry of a plan and of a
    /// task list are both done, and a failed call and an error both failed.
    #[test]
    fn one_glyph_has_one_meaning_over_the_whole_transcript() {
        let mut marks = vec![
            (USER_MARKER, "the user's"),
            (INPUT_PROMPT, "the user's"),
            (OPTION_PICKED, "the user's"),
            (ERROR_MARKER, "failed"),
            (CALL_FAILED, "failed"),
            (CALL_DONE, "done"),
            (CALL_RUNNING, "in progress"),
            (CALL_PENDING, "pending"),
            (CANCELLED, "cancelled"),
            (STOP_NOTE, "a turn that stopped for a reason"),
            (FOLDED, "closed"),
            (UNFOLDED, "open"),
            (TURN_DIVIDER, "a boundary"),
            (INPUT_RULE, "a boundary"),
            (RULE, "a boundary"),
            (SUBAGENT, "a subagent"),
            (SEPARATOR, "a separator"),
            ("…", "omitted or forthcoming text"),
            ("↓", "more below"),
            (PLAN_TODO, "to do"),
            (PLAN_DOING, "in progress"),
            (PLAN_DONE, "done"),
            (TASK_TODO, "to do"),
            (TASK_DONE, "done"),
            (CODE_CONTINUATION, "a line goes on"),
            (QUOTE_BAR, "a quote"),
        ];
        marks.extend(LIST_BULLETS.iter().map(|bullet| (*bullet, "a list item")));
        marks.extend(KINDS.iter().map(|(kind, glyph)| (*glyph, *kind)));
        marks.extend(SPINNER.iter().map(|glyph| (*glyph, "in progress")));
        marks.push((KIND_FALLBACK, "a call of another kind"));
        marks.push((GROUP, "a group of calls"));
        marks.push((SESSION_IDLE, "a session that waits"));
        marks.push((QUESTION_ACTOR.glyph, "waits for a person"));
        marks.push((WAITS, "waits for a person"));
        marks.push((SESSION_ENDED, "a session that ended"));
        marks.push(("∙", "a note"));
        marks.push(("·", "a separator"));
        marks.push((PROMPT_BAR, "a prompt"));
        marks.push((USER_ACTOR.glyph, "a prompt"));
        marks.push((DEVELOPER_ACTOR.glyph, "a prompt"));
        marks.push((CONTEXT_USED, "a share of the context"));
        marks.push((CONTEXT_FREE, "a share of the context"));
        // A brief has no glyph: it is a folded row.
        assert!(SYSTEM_ACTOR.glyph.is_empty());
        // A typed prompt and a prompt of the daemon share the bar, and their
        // colours and the label of the daemon's tell them apart.
        assert!(USER_ACTOR.style.fg != DEVELOPER_ACTOR.style.fg);
        // The colour of what waits for a person is the warning colour.
        assert_eq!(QUESTION_ACTOR.style, WARNING);
        // A move names the old place and the new, as a renamed file does.
        let rename = "→";

        for (glyph, meaning) in &marks {
            for (other, said) in &marks {
                let (glyph, other) = (glyph.trim(), other.trim());
                assert!(
                    glyph != other || meaning == said,
                    "{glyph} means both {meaning} and {said}"
                );
            }
        }
        assert!(
            marks
                .iter()
                .all(|(glyph, meaning)| glyph.trim() != rename || *meaning == "move"),
            "{rename} is a move: {marks:?}"
        );
    }
}
