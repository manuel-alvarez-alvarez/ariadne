import { FileIcon, ImageIcon, PaperclipIcon, SendIcon, SquareIcon, XIcon } from "lucide-react"
import type { ClipboardEvent, KeyboardEvent, ReactNode, RefObject } from "react"
import { useId, useLayoutEffect, useRef } from "react"

import type { TrajectorySnapshotDto } from "@/api"
import { IconButton } from "@/components/icon-button"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/format"
import { shortcutLabel } from "@/lib/shortcuts"

import { attachmentName, type DraftAttachment, imagesOf, NO_IMAGES } from "./attachments"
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

/** A list under the box: the slash commands, or the paths of an `@` word. */
export interface Suggestions {
  label: "Slash commands" | "Files"
  items: { key: string; title: string; description?: string; hint?: string; pick: () => void }[]
  /** What it says with no item. */
  empty: string
  /** True while its items are still read, so Enter sends nothing yet. */
  waiting?: boolean
}

function SuggestionList({ list, picked }: { list: Suggestions; picked: number }) {
  if (list.items.length === 0) {
    return <p className="pt-1 font-mono text-xs text-muted-foreground">{list.empty}</p>
  }
  return (
    <div
      role="listbox"
      aria-label={list.label}
      className="mt-1 max-h-40 space-y-0.5 overflow-y-auto rounded-md border p-1 font-mono text-xs"
    >
      {list.items.map((item, index) => (
        <div
          key={item.key}
          ref={index === picked ? (el) => el?.scrollIntoView?.({ block: "nearest" }) : undefined}
          role="option"
          aria-selected={index === picked}
          tabIndex={-1}
          // A press must not take the keyboard from the composer, and a tap
          // or a click completes the entry for editing.
          onPointerDown={(event) => event.preventDefault()}
          onClick={item.pick}
          onKeyDown={() => undefined}
          className={cn(
            "flex cursor-pointer items-baseline gap-2 rounded px-2 py-1.5 hover:bg-muted",
            index === picked && "bg-primary text-primary-foreground hover:bg-primary",
          )}
        >
          <span className={cn(item.description === undefined ? "min-w-0 truncate" : "shrink-0")}>
            {item.title}
          </span>
          {item.description === undefined ? null : (
            <span className={cn("min-w-0 truncate", index !== picked && "text-muted-foreground")}>
              {item.description}
            </span>
          )}
          {item.hint ? (
            <span className={cn("shrink-0", index !== picked && "text-muted-foreground")}>
              {item.hint}
            </span>
          ) : null}
        </div>
      ))}
    </div>
  )
}

/** The attachments of the draft, each with the control that removes it. */
function Attachments({
  attachments,
  onRemove,
}: {
  attachments: readonly DraftAttachment[]
  onRemove: (id: string) => void
}) {
  if (attachments.length === 0) return null
  return (
    <ul aria-label="Attachments" className="flex max-h-20 flex-wrap gap-1 overflow-y-auto pb-1">
      {attachments.map((one) => {
        const Icon = one.type === "image" ? ImageIcon : FileIcon
        return (
          <li
            key={one.id}
            className="flex max-w-full min-w-0 items-center gap-1.5 rounded-md border py-0.5 pr-0.5 pl-2 font-mono text-xs"
          >
            <Icon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
            <span className="min-w-0 truncate">{attachmentName(one)}</span>
            <IconButton
              size="icon-xs"
              variant="ghost"
              icon={<XIcon />}
              label={`Remove ${attachmentName(one)}`}
              onClick={() => onRemove(one.id)}
            />
          </li>
        )
      })}
    </ul>
  )
}

/** The button that opens the file dialog for images. */
function AttachImage({
  disabled,
  reason,
  onFiles,
}: {
  disabled: boolean
  reason: string | undefined
  onFiles: (files: File[]) => void
}) {
  const input = useRef<HTMLInputElement>(null)
  const describedBy = useId()
  return (
    // A disabled button takes no pointer, so the reason is on what holds it.
    <span title={reason} className="absolute right-1 bottom-1">
      <IconButton
        size="icon-sm"
        variant="ghost"
        icon={<PaperclipIcon />}
        label="Attach image"
        disabled={disabled}
        aria-describedby={reason ? describedBy : undefined}
        onClick={() => input.current?.click()}
      />
      {reason ? (
        <span id={describedBy} className="sr-only">
          {reason}
        </span>
      ) : null}
      <input
        ref={input}
        type="file"
        accept="image/*"
        multiple
        hidden
        aria-label="Image files"
        onChange={(event) => {
          onFiles(Array.from(event.target.files ?? []))
          // The same file can be chosen again.
          event.target.value = ""
        }}
      />
    </span>
  )
}

/**
 * The composer row: the menu, the message box with its image button,
 * attachments and suggestions, the Stop, send-now and Send controls. A child's view has no input, so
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
  attachments,
  refusal,
  takesImages,
  onImages,
  onFiles,
  onRemoveAttachment,
  onChange,
  onSelect,
  onKeyDown,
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
  suggestions: Suggestions | undefined
  picked: number
  attachments: readonly DraftAttachment[]
  /** Why the last input was refused. */
  refusal: string | null
  /** The agent's `prompt_capabilities.image`. */
  takesImages: boolean
  /** Images that were pasted. */
  onImages: (files: File[]) => void
  /** The files of the file dialog. */
  onFiles: (files: File[]) => void
  onRemoveAttachment: (id: string) => void
  onChange: (text: string, at: number) => void
  onSelect: (at: number) => void
  onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void
  onSend: () => void
  /** What a send now does to the running turn; none between turns. */
  sendNow: TrajectorySnapshotDto["session"]["send_now"] | undefined
  onSendNow: () => void
  onStop: () => void
}) {
  const readOnly = child !== undefined
  const empty = draft.trim().length === 0 && attachments.length === 0

  function onPaste(event: ClipboardEvent<HTMLTextAreaElement>) {
    const images = imagesOf(event.clipboardData.files)
    if (images.length === 0) return
    // Text beside the image still pastes as text.
    if (!event.clipboardData.getData("text/plain")) event.preventDefault()
    onImages(images)
  }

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
        <Attachments attachments={attachments} onRemove={onRemoveAttachment} />
        {refusal ? (
          <p role="alert" className="pb-1 text-xs break-words text-status-danger-fg">
            {refusal}
          </p>
        ) : null}
        {/* The image button is inside the box, so a narrow row keeps its controls. */}
        <div className="relative">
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
            onPaste={onPaste}
            className="block w-full resize-none rounded-md border border-transparent bg-transparent py-2 pr-9 pl-2 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50"
          />
          <AttachImage
            disabled={!live || !takesImages}
            reason={takesImages ? undefined : NO_IMAGES}
            onFiles={onFiles}
          />
        </div>
        {live ? null : (
          <p className="pt-1 text-xs text-muted-foreground">
            This session has ended. Resume it to talk to it.
          </p>
        )}
        {suggestions ? <SuggestionList list={suggestions} picked={picked} /> : null}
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
          disabled={!live || empty}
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
        disabled={!live || empty}
        className="shrink-0"
      />
    </div>
  )
}
