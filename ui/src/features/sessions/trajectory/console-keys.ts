/**
 * Every key of the turn console, by zone, for the list that `?` opens (sessions-terminals-and-logs,
 * "Keys overlay", in the form of desktop-app, "Two key zones of the console",
 * "Cursor of the transcript", "Raw view key", "Up and Down in the input", "Key that
 * opens the key overlay"). `ui/README.md` and
 * `SHORTCUT_HELP` (`hooks/use-global-shortcuts.ts`) say the same, so a key
 * that moves is changed in the three.
 *
 * A key of the terminal that is a browser or an app key is not here: Tab and
 * Shift+Tab keep the browser's focus order, and Ctrl-N, Ctrl-P, Ctrl-T,
 * Ctrl-C, Ctrl-D, Ctrl-O and Ctrl-B do nothing in the console. The editing
 * keys of the input box are the browser's own, so the list names none.
 */

interface KeyGroup {
  zone: string
  keys: readonly { keys: string; what: string }[]
}

export const CONSOLE_KEYS: readonly KeyGroup[] = [
  {
    zone: "Input",
    keys: [
      { keys: "Enter", what: "send the prompt" },
      { keys: "Shift+Enter", what: "add a line" },
      { keys: "⌘Enter", what: "send now: steer or interrupt; from an empty box, the first queued" },
      { keys: "↑ ↓", what: "box rows, then prompt history; the draft comes back" },
      { keys: "Esc", what: "cancel the running turn; idle and empty, go to the transcript" },
      { keys: "/", what: "open the slash commands" },
      { keys: "↑ ↓ Enter", what: "pick and complete a slash command" },
      { keys: "End", what: "in an empty box, follow the newest output" },
    ],
  },
  {
    zone: "Queue",
    keys: [
      { keys: "Tab", what: "reach a queued message and its buttons" },
      { keys: "Enter", what: "take the message back to edit it" },
      { keys: "Delete", what: "remove the message" },
      { keys: "Alt+↑ ↓", what: "move the message" },
      { keys: "⌘Enter", what: "send the message now" },
    ],
  },
  {
    zone: "Permission",
    keys: [
      { keys: "↑ ↓", what: "pick an option, from an empty box" },
      { keys: "1-9", what: "pick the option of that number" },
      { keys: "Enter", what: "answer with the picked option" },
      { keys: "click", what: "answer with that option" },
    ],
  },
  {
    zone: "Question",
    keys: [
      { keys: "↑ ↓ 1-9", what: "pick a choice" },
      { keys: "Space", what: "check a multi-select choice" },
      { keys: "Enter", what: "answer and advance" },
      { keys: "click", what: "pick a choice" },
    ],
  },
  {
    zone: "Transcript",
    keys: [
      { keys: "↑ ↓ j k", what: "select messages, questions, runs, steps" },
      { keys: "Enter →", what: "open the item in place" },
      { keys: "←", what: "close the item, or go to its run" },
      { keys: "r", what: "show the raw input and output of a call" },
      { keys: "y", what: "copy the item" },
      { keys: "Home End", what: "go to the first or the newest item; End follows" },
      { keys: "Esc", what: "give the keys back to the input" },
      { keys: "a letter", what: "give the keys back to the input and type it" },
    ],
  },
  {
    zone: "Prompts",
    keys: [
      { keys: "Alt+PgUp", what: "the previous prompt" },
      { keys: "Alt+PgDn", what: "the next prompt" },
    ],
  },
  {
    zone: "Tabs",
    keys: [
      { keys: "Enter", what: "on a subagent row, open its tab" },
      { keys: "Esc", what: "in a subagent tab, back to main" },
    ],
  },
  {
    zone: "Everywhere",
    keys: [
      { keys: "PgUp PgDn", what: "scroll the transcript by one view height" },
      { keys: "Tab", what: "the browser's focus order, never trapped" },
      { keys: "⌘Esc", what: "leave the console for the pane around it" },
      { keys: "Ctrl+F", what: "find text in the console" },
      { keys: "Ctrl+G", what: "pick the mode and the options" },
      { keys: "?", what: "open this list, from the transcript or an empty box" },
    ],
  },
]
