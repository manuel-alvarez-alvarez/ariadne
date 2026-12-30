/**
 * The app's global chords, bound once by the shell.
 *
 * One listener for all of them, on `window` and in the bubble phase: a
 * shortcut is the *last* thing a keystroke should mean, so anything that
 * handled it first — a dialog's own binding, an editor's own chord — keeps
 * it (the `defaultPrevented` check).
 *
 * Two vocabularies (see `@/lib/shortcuts`): ⌘ chords for the two things that
 * open over everything, and typed chords for the rest — `n` for the New dialog,
 * `[` for the sidebar rail, `?` for the sheet that lists all of this, `g` then
 * a letter for the screens, the way keyboard-first apps spell navigation.
 * The ⌘ chords are matched first and fire wherever the keyboard is, a text
 * field and a session's console included — the same as every browser's own
 * ⌘K — but not while a dialog or a menu is up, where a second one opening
 * over it would be a surprise. Typed chords are guarded twice over: never
 * while the keystroke is text (a field, an editor, a session's console),
 * and never from inside a dialog or a menu, where a bare letter belongs to
 * whatever is on top.
 *
 * `Escape` is deliberately absent. It belongs to whatever is on top (the
 * palette, then the panel stack), and Base UI's dialogs already close the
 * topmost one; a global handler would close two layers at a time. A
 * console's own ⌘Escape — leaving it for the pane or the modal around it —
 * is bound in `features/sessions/trajectory/trajectory-console.tsx`, not here.
 */

import { useEffect, useRef } from "react"

import type { NewKind } from "@/features/new/choices"
import { CONSOLE_KEYS } from "@/features/sessions/trajectory/console-keys"
import {
  isTypingTarget,
  type KeySequence,
  keySequenceLabel,
  matchesHelpKey,
  matchesKeySequence,
  matchesShortcut,
  type Shortcut,
  sequenceLead,
  shortcutLabel,
  type TypingTarget,
} from "@/lib/shortcuts"
import { paths } from "@/routes/paths"

/** ⌘K / Ctrl+K — the command palette. */
export const PALETTE_SHORTCUT: Shortcut = { key: "k" }

/** ⌘, / Ctrl+, — settings, as every desktop app spells it. */
export const SETTINGS_SHORTCUT: Shortcut = { key: "," }

/** `N` — the New dialog, from any screen, on the kind of the last create. */
export const NEW_SHORTCUT: KeySequence = { key: "n" }

/**
 * ⌘1, ⌘2 and ⌘3 — the kinds of the New dialog, in the order of its switch. The
 * dialog binds them itself (`features/new/new-dialog.tsx`): they are its own
 * keys, and mean nothing while it is closed.
 */
export const NEW_KIND_SHORTCUTS: readonly { kind: NewKind; chord: Shortcut }[] = [
  { kind: "session", chord: { key: "1" } },
  { kind: "task", chord: { key: "2" } },
  { kind: "goal", chord: { key: "3" } },
]

/** `?` — the cheat sheet, which is where the rest of these are written down. */
export const HELP_SHORTCUT: KeySequence = { key: "?" }

/**
 * `[` — fold the sidebar down to an icon rail, and back.
 *
 * The bracket because every editor spells "collapse the panel on that side"
 * this way, and because it is not a letter: a screen the sidebar names has no
 * claim on it.
 */
export const SIDEBAR_SHORTCUT: KeySequence = { key: "[" }

/**
 * `G` then a letter — every screen the sidebar lists, in its order, keyed by
 * its initial (`g`oals, `s`essions, `p`rofiles, `a`gents, `h`osts, `r`epositories).
 *
 * Keyed by path so the palette can label its "Go to …" rows from the same list
 * the shell binds, rather than spelling the chords twice.
 */
const SCREEN_SHORTCUTS: readonly { path: string; label: string; chord: KeySequence }[] = [
  { path: paths.goals(), label: "Goals", chord: { lead: "g", key: "g" } },
  { path: paths.sessions(), label: "Sessions", chord: { lead: "g", key: "s" } },
  { path: paths.skills(), label: "Skills", chord: { lead: "g", key: "k" } },
  { path: paths.agents(), label: "Agents", chord: { lead: "g", key: "a" } },
  { path: paths.hosts(), label: "Hosts", chord: { lead: "g", key: "h" } },
  { path: paths.repositories(), label: "Repositories", chord: { lead: "g", key: "r" } },
]

/** The chord of a screen the palette lists, if it has one. */
export function screenShortcut(path: string): KeySequence | undefined {
  return SCREEN_SHORTCUTS.find((screen) => screen.path === path)?.chord
}

/** Every typed chord, which is what tells a lead key from an ordinary one. */
const TYPED_SHORTCUTS: readonly KeySequence[] = [
  NEW_SHORTCUT,
  SIDEBAR_SHORTCUT,
  ...SCREEN_SHORTCUTS.map((screen) => screen.chord),
]

/**
 * One line of the cheat sheet: the chord as it is typed, and what it does.
 * A key of a session's console names its zone of the console.
 */
interface ShortcutHelp {
  keys: string
  what: string
  zone?: string
}

/**
 * Every chord there is, in the order the cheat sheet lists them.
 *
 * Spelled from the declarations above rather than written out a second time,
 * so a chord that moves cannot leave the sheet — and `ui/README.md`'s keyboard
 * table is the same list in the same order. See `ui/AGENTS.md` for how these
 * chords are bound and guarded.
 *
 * `Escape` is on it and is bound by nothing: it belongs to whatever is on top,
 * and Base UI's dialogs already close the topmost one (see the note above).
 * The sheet still has to say so — a key that works is a key worth writing
 * down, whoever implements it.
 */
export const SHORTCUT_HELP: readonly ShortcutHelp[] = [
  { keys: shortcutLabel(PALETTE_SHORTCUT), what: "Open the command palette" },
  { keys: shortcutLabel(SETTINGS_SHORTCUT), what: "Open settings" },
  { keys: keySequenceLabel(NEW_SHORTCUT), what: "New session, task or goal, from any screen" },
  ...NEW_KIND_SHORTCUTS.map(({ kind, chord }) => ({
    keys: shortcutLabel(chord),
    what: `Pick ${kind[0]?.toUpperCase()}${kind.slice(1)} in the New dialog`,
  })),
  { keys: shortcutLabel({ key: "Enter" }), what: "Create, or save the open form" },
  { keys: keySequenceLabel(SIDEBAR_SHORTCUT), what: "Fold the sidebar to a rail, and back" },
  ...SCREEN_SHORTCUTS.map((screen) => ({
    keys: keySequenceLabel(screen.chord),
    what: `Go to ${screen.label}`,
  })),
  { keys: keySequenceLabel(HELP_SHORTCUT), what: "Show this list" },
  { keys: "Esc", what: "Close the palette, then the topmost panel" },
  {
    keys: shortcutLabel({ key: "Esc" }),
    what: "Leave a focused console for the pane or the modal around it",
  },
  { keys: "? in a console", what: "The console's keys, by zone" },
  // The keys of a session's console, zone by zone, as its `?` overlay lists them.
  ...CONSOLE_KEYS.flatMap((group) => group.keys.map((key) => ({ ...key, zone: group.zone }))),
]

/**
 * How long a lead key waits for its second half. Long enough to be typed
 * deliberately, short enough that a `g` typed at the wrong moment is forgotten
 * before the next unrelated keystroke means something.
 */
const SEQUENCE_TIMEOUT_MS = 1500

/** Where a bare letter is not ours: anything layered over the screen. */
const OVERLAY_SELECTOR = '[role="dialog"],[role="alertdialog"],[role="menu"],[role="listbox"]'

interface GlobalShortcutHandlers {
  onOpenPalette: () => void
  onOpenSettings: () => void
  onNew: () => void
  onOpenShortcuts: () => void
  onNavigate: (path: string) => void
  onToggleSidebar: () => void
}

export function useGlobalShortcuts({
  onOpenPalette,
  onOpenSettings,
  onNew,
  onOpenShortcuts,
  onNavigate,
  onToggleSidebar,
}: GlobalShortcutHandlers): void {
  /** The lead key waiting for the rest of its sequence. */
  const pending = useRef<{ key: string; timer: number } | null>(null)

  useEffect(() => {
    function clearPending() {
      if (pending.current) window.clearTimeout(pending.current.timer)
      pending.current = null
    }

    function onKeyDown(event: KeyboardEvent) {
      // Somebody already acted on this keystroke (an open combobox, an
      // editor's own bindings); a second meaning would be a surprise.
      if (event.defaultPrevented) return

      // A dialog or a menu is up: it owns every keystroke aimed at it, the
      // ⌘ chords below included — a second one opening over it would be a
      // surprise.
      const inOverlay = event.target instanceof Element && event.target.closest(OVERLAY_SELECTOR)

      const held =
        !inOverlay && matchesShortcut(event, PALETTE_SHORTCUT)
          ? onOpenPalette
          : !inOverlay && matchesShortcut(event, SETTINGS_SHORTCUT)
            ? onOpenSettings
            : null
      if (held) {
        clearPending()
        // Both chords are the browser's too (⌘K focuses the address bar in
        // Chrome, ⌘, opens preferences in Safari) — claim them, wherever the
        // keyboard is: a text field and a session's console included.
        event.preventDefault()
        held()
        return
      }

      // Where the keystroke is going owns it: a text field, an editor, or the
      // console a session is being typed into.
      if (isTypingTarget(event.target as TypingTarget | null)) return

      // A dialog or a menu is up: a bare letter is being typed *at it*.
      if (inOverlay) return

      const lead = pending.current?.key ?? null
      const screen = SCREEN_SHORTCUTS.find(({ chord }) => matchesKeySequence(event, chord, lead))
      const handler = screen
        ? () => onNavigate(screen.path)
        : matchesKeySequence(event, NEW_SHORTCUT, lead)
          ? onNew
          : matchesKeySequence(event, SIDEBAR_SHORTCUT, lead)
            ? onToggleSidebar
            : // Typed, but not bare: `?` carries the Shift it takes to type it.
              matchesHelpKey(event)
              ? onOpenShortcuts
              : null

      if (handler) {
        clearPending()
        event.preventDefault()
        handler()
        return
      }

      // Not a chord: either it opens one, or it ends the wait for the lead that
      // was pending — a `g` followed by anything else is nothing at all.
      const opens = sequenceLead(event, TYPED_SHORTCUTS)
      clearPending()
      if (opens) {
        event.preventDefault()
        pending.current = {
          key: opens,
          timer: window.setTimeout(() => {
            pending.current = null
          }, SEQUENCE_TIMEOUT_MS),
        }
      }
    }

    window.addEventListener("keydown", onKeyDown)
    return () => {
      window.removeEventListener("keydown", onKeyDown)
      clearPending()
    }
  }, [onOpenPalette, onOpenSettings, onNew, onOpenShortcuts, onNavigate, onToggleSidebar])
}
