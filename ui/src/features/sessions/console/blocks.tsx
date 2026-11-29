import {
  BotIcon,
  CircleHelpIcon,
  CodeIcon,
  Loader2Icon,
  ScrollTextIcon,
  UserIcon,
} from "lucide-react"
import type { KeyboardEvent, ReactNode } from "react"
import { Markdown } from "@/components/markdown"
import { NamedIcon } from "@/components/named-icon"
import { cn } from "@/lib/format"

import type { PermissionOption } from "./transcript"

/**
 * Who a message is from: the daemon's seat brief, a daemon prompt, a person,
 * or the agent, and a question the agent asks.
 */
type Actor = "System" | "Developer" | "User" | "Assistant" | "Question"

const ACTOR_ICONS = {
  System: ScrollTextIcon,
  Developer: CodeIcon,
  User: UserIcon,
  Assistant: BotIcon,
  Question: CircleHelpIcon,
} as const

const ACTOR_FRAMES: Record<Actor, string> = {
  System: "border-l-2 border-muted-foreground bg-muted/70 ring-1 ring-inset ring-border",
  Developer: "bg-muted/50 ring-1 ring-inset ring-border/60",
  User: "bg-primary/12 ring-1 ring-inset ring-border/50",
  Assistant: "ring-1 ring-inset ring-border/40",
  Question: "bg-muted/30 ring-1 ring-inset ring-question-fg/40",
}

/**
 * One message, whole, as Markdown: its actor's icon and label, then the
 * time it was sent. Text between the `untrusted` marks keeps its highlight.
 */
export function MessageBox({
  actor,
  text,
  queued,
  time,
  children,
}: {
  actor: Actor
  text: string
  queued?: boolean
  time?: string
  /** What the message shows under its text: its media blocks. */
  children?: ReactNode
}) {
  const Icon = ACTOR_ICONS[actor]
  return (
    <section
      aria-label={`${actor} message`}
      data-actor={actor}
      className={cn("rounded-md px-2 py-1.5", ACTOR_FRAMES[actor])}
    >
      <div className="mb-1 flex items-center gap-1.5 text-xs font-semibold text-foreground">
        <NamedIcon icon={Icon} label={actor} />
        <span>{actor}</span>
        {queued ? (
          <span className="rounded bg-muted px-1 font-mono text-[11px] font-normal text-muted-foreground">
            queued
          </span>
        ) : null}
        {time ? (
          <span
            data-block-time
            className="ml-auto shrink-0 font-mono text-[11px] font-normal text-muted-foreground tabular-nums"
          >
            {time}
          </span>
        ) : null}
      </div>
      <div className="min-w-0">
        <Markdown>{text}</Markdown>
        {children}
      </div>
    </section>
  )
}

export function PermissionPicker({
  options,
  selected,
  answering,
  onSelect,
  onAnswer,
  onKeyDown,
}: {
  options: PermissionOption[]
  selected: number
  answering: string | null
  onSelect: (index: number) => void
  onAnswer: (option: PermissionOption) => void
  onKeyDown: (event: KeyboardEvent) => boolean
}) {
  return (
    <div
      role="listbox"
      aria-label="Answer the permission"
      tabIndex={0}
      onKeyDown={onKeyDown}
      className="mt-2 space-y-0.5 rounded-md outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
    >
      {options.map((option, index) => (
        <div
          key={option.id}
          role="option"
          aria-selected={index === selected}
          aria-disabled={answering !== null}
          tabIndex={-1}
          onMouseEnter={() => onSelect(index)}
          onClick={() => answering === null && onAnswer(option)}
          onKeyDown={() => undefined}
          className={cn(
            "flex cursor-pointer items-center gap-2 rounded px-2 py-1 font-mono",
            index === selected ? "bg-primary text-primary-foreground" : "hover:bg-muted",
          )}
        >
          <span className={cn("w-4 text-right", index !== selected && "text-muted-foreground")}>
            {index + 1}.
          </span>
          {option.name}
          {answering === option.id ? (
            <Loader2Icon className="size-3 animate-spin" aria-hidden />
          ) : null}
        </div>
      ))}
    </div>
  )
}

/** A prompt uses the same whole-message frame as agent messages. */
export function PromptBox({
  text,
  actor = "User",
  time,
  queued,
}: {
  text: string
  actor?: string
  time?: string
  queued?: boolean
  fold?: { open: boolean; onToggle: () => void }
}) {
  return (
    <MessageBox
      actor={actor === "You" ? "User" : (actor as Actor)}
      text={text}
      time={time}
      queued={queued}
    />
  )
}
