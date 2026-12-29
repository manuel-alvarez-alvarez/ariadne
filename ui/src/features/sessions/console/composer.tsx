import { SendIcon, SquareIcon } from "lucide-react"
import type { KeyboardEvent, ReactNode, RefObject } from "react"
import { useLayoutEffect } from "react"

import type { TrajectorySnapshotDto } from "@/api"
import { IconButton } from "@/components/icon-button"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/format"
import { shortcutLabel } from "@/lib/shortcuts"

import type { AgentCommand } from "./transcript"

/** The most commands the suggestion list shows. */
const SUGGESTIONS = 8

/** What the send-now control says, by what the daemon does to the running turn. */
const SEND_NOW_LABELS = { steer: "steer", interrupt: "interrupt and send" } as const

/** The lines the composer grows to before it scrolls inside. */
const COMPOSER_LINES = 6

/** The commands a typed `/word` names, while the cursor is still in that word. */
export function suggest(
  commands: AgentCommand[],
  draft: string,
  cursor: number,
): AgentCommand[] | undefined {
  if (commands.length === 0 || !draft.startsWith("/") || /\s/.test(draft.slice(0, cursor))) {
    return undefined
  }
  const typed = (draft.split(/\s/)[0] ?? "").slice(1).toLowerCase()
  const matching = commands.filter((command) => command.name.toLowerCase().includes(typed))
  const first = matching.filter((command) => command.name.toLowerCase().startsWith(typed))
  return [...first, ...matching.filter((command) => !first.includes(command))].slice(0, SUGGESTIONS)
}

function SuggestionList({
  commands,
  picked,
  onPick,
}: {
  commands: AgentCommand[]
  picked: number
  onPick: (command: AgentCommand) => void
}) {
  if (commands.length === 0) {
    return <p className="pt-1 font-mono text-xs text-muted-foreground">no matching command</p>
  }
  return (
    <div
      role="listbox"
      aria-label="Slash commands"
      className="mt-1 space-y-0.5 rounded-md border p-1 font-mono text-xs"
    >
      {commands.map((command, index) => (
        <div
          key={command.name}
          role="option"
          aria-selected={index === picked}
          tabIndex={-1}
          // A press must not take the keyboard from the composer, and a tap
          // or a click completes the command for editing.
          onPointerDown={(event) => event.preventDefault()}
          onClick={() => onPick(command)}
          onKeyDown={() => undefined}
          className={cn(
            "flex cursor-pointer items-baseline gap-2 rounded px-2 py-1.5 hover:bg-muted",
            index === picked && "bg-primary text-primary-foreground hover:bg-primary",
          )}
        >
          <span className="shrink-0">/{command.name}</span>
          <span className={cn("min-w-0 truncate", index !== picked && "text-muted-foreground")}>
            {command.description}
          </span>
          {command.hint ? (
            <span className={cn("shrink-0", index !== picked && "text-muted-foreground")}>
              {command.hint}
            </span>
          ) : null}
        </div>
      ))}
    </div>
  )
}

/**
 * The composer row: the menu, the message box with its suggestions, the Stop,
 * send-now and Send controls. A child's view has no input, so
 * there it is a line that says so.
 */
export function Composer({
  fieldRef,
  menu,
  draft,
  live,
  running,
  child,
  suggestions,
  picked,
  onChange,
  onSelect,
  onKeyDown,
  onPick,
  onSend,
  sendNow,
  onSendNow,
  onStop,
}: {
  fieldRef: RefObject<HTMLTextAreaElement | null>
  /** The plus menu, drawn at the row's start. */
  menu: ReactNode
  draft: string
  live: boolean
  running: boolean
  /** The child whose view is shown; none for `main`. */
  child: { cancellable: boolean } | undefined
  suggestions: AgentCommand[] | undefined
  picked: number
  onChange: (text: string, at: number) => void
  onSelect: (at: number) => void
  onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void
  onPick: (command: AgentCommand) => void
  onSend: () => void
  /** What a send now does to the running turn; none between turns. */
  sendNow: TrajectorySnapshotDto["session"]["send_now"] | undefined
  onSendNow: () => void
  onStop: () => void
}) {
  const readOnly = child !== undefined

  // The composer is one line, grows with its text to six, then scrolls inside.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the draft is what changes the height
  useLayoutEffect(() => {
    const el = fieldRef.current
    if (!el) return
    const style = getComputedStyle(el)
    const line = Number.parseFloat(style.lineHeight) || 20
    const chrome =
      Number.parseFloat(style.paddingTop || "0") +
      Number.parseFloat(style.paddingBottom || "0") +
      Number.parseFloat(style.borderTopWidth || "0") +
      Number.parseFloat(style.borderBottomWidth || "0")
    const most = line * COMPOSER_LINES + chrome
    el.style.height = "auto"
    el.style.height = `${Math.min(el.scrollHeight, most)}px`
    el.style.overflowY = el.scrollHeight > most ? "auto" : "hidden"
  }, [draft, readOnly])

  if (child) {
    return (
      <div className="border-t px-3 py-2 font-mono text-xs text-muted-foreground">
        <div className="flex items-center gap-2">
          {menu}
          <span>
            read-only · arrows switch view · {child.cancellable ? "esc cancel" : "esc back"}
          </span>
        </div>
      </div>
    )
  }

  return (
    <div className="mx-3 my-2 flex items-end gap-1.5 rounded-lg border bg-background p-2 shadow-xs">
      {menu}
      <div className="min-w-12 flex-1">
        <textarea
          ref={fieldRef}
          aria-label="Message the agent"
          value={draft}
          disabled={!live}
          rows={1}
          placeholder={
            !live ? undefined : "Message the agent. Enter sends, Shift+Enter adds a line."
          }
          onChange={(event) => onChange(event.target.value, event.target.selectionStart)}
          onSelect={(event) => onSelect(event.currentTarget.selectionStart)}
          onKeyDown={onKeyDown}
          className="block w-full resize-none rounded-md border border-transparent bg-transparent px-2 py-2 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50"
        />
        {live ? null : (
          <p className="pt-1 text-xs text-muted-foreground">
            This session has ended. Resume it to talk to it.
          </p>
        )}
        {suggestions ? (
          <SuggestionList commands={suggestions} picked={picked} onPick={onPick} />
        ) : null}
      </div>
      {running ? (
        <IconButton
          size="icon"
          icon={<SquareIcon />}
          label="Stop the turn"
          onClick={onStop}
          className="shrink-0"
        />
      ) : null}
      {sendNow ? (
        <Button
          variant="outline"
          title={`${SEND_NOW_LABELS[sendNow]}: send now (${shortcutLabel({ key: "Enter" })})`}
          onClick={onSendNow}
          disabled={!live || draft.trim().length === 0}
          // In a narrow console it gives up its words, never Send its place.
          className="min-w-0 shrink px-2"
        >
          <span className="truncate">{SEND_NOW_LABELS[sendNow]}</span>
        </Button>
      ) : null}
      <IconButton
        size="icon"
        variant="default"
        icon={<SendIcon />}
        label="Send"
        onClick={onSend}
        disabled={!live || draft.trim().length === 0}
        className="shrink-0"
      />
    </div>
  )
}
