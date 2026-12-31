/**
 * The queued messages of the user, over the composer (desktop-app, "List of the queued messages").
 * Each
 * row takes the keys of the list, and has a button for each action.
 */

import { ArrowDownIcon, ArrowUpIcon, PencilIcon, SendIcon, Trash2Icon } from "lucide-react"
import { type KeyboardEvent, useLayoutEffect, useRef } from "react"

import type { QueuedMessageDto } from "@/api"
import { IconButton } from "@/components/icon-button"

/** A message with no text holds attachments alone, which the queue does not list. */
const ATTACHMENTS_ONLY = "(attachments only)"

export interface QueueActions {
  send: (id: string) => void
  edit: (id: string) => void
  remove: (id: string) => void
  move: (id: string, position: number) => void
}

export function QueuedMessages({
  queued,
  actions,
}: {
  queued: readonly QueuedMessageDto[]
  actions: QueueActions
}) {
  const list = useRef<HTMLUListElement>(null)
  // The row a key moved keeps the keyboard, wherever the new order puts it.
  const moved = useRef<string | null>(null)

  useLayoutEffect(() => {
    const id = moved.current
    moved.current = null
    if (id === null || queued.length === 0) return
    // Never take the keyboard from another control, such as the composer.
    const active = document.activeElement
    if (active !== document.body && !list.current?.contains(active)) return
    list.current?.querySelector<HTMLElement>(`[data-queued="${id}"]`)?.focus()
  }, [queued])

  if (queued.length === 0) return null

  // Edit gives back the text alone, so a message with none would lose what it holds.
  const editable = (id: string) => queued.some((one) => one.id === id && one.text.length > 0)

  function move(id: string, position: number) {
    if (position < 0 || position >= queued.length) return
    moved.current = id
    actions.move(id, position)
  }

  function onKey(event: KeyboardEvent<HTMLLIElement>, id: string, at: number) {
    // A button of the row has its own Enter.
    if (event.target !== event.currentTarget) return
    const { key, altKey, ctrlKey, metaKey, shiftKey } = event
    if (shiftKey) return
    if (ctrlKey || metaKey) {
      // The chord that sends now from the composer (desktop-app, "Send-now chord during a turn").
      if (key !== "Enter" || altKey) return
      actions.send(id)
    } else if (altKey) {
      if (key === "ArrowUp") move(id, at - 1)
      else if (key === "ArrowDown") move(id, at + 1)
      else return
    } else if (key === "Enter") {
      if (editable(id)) actions.edit(id)
    } else if (key === "Delete" || key === "Backspace") actions.remove(id)
    else return
    event.preventDefault()
  }

  return (
    <ul
      ref={list}
      aria-label="Queued messages"
      className="mx-3 mt-2 max-h-40 space-y-1 overflow-y-auto font-mono text-xs"
    >
      {queued.map((message, at) => (
        <li
          key={message.id}
          data-queued={message.id}
          // biome-ignore lint/a11y/noNoninteractiveTabindex: the row takes the keys of the queue
          tabIndex={0}
          aria-label={`Queued message: ${message.text || ATTACHMENTS_ONLY}`}
          onKeyDown={(event) => onKey(event, message.id, at)}
          className="flex items-center gap-2 rounded-md border border-dashed px-2 py-1 outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
        >
          <span className="shrink-0 text-muted-foreground">
            <span aria-hidden>○ </span>queued
          </span>
          <span className="min-w-0 flex-1 truncate">{message.text || ATTACHMENTS_ONLY}</span>
          <IconButton
            size="icon-xs"
            icon={<SendIcon />}
            label="Send now"
            onClick={() => actions.send(message.id)}
          />
          <IconButton
            size="icon-xs"
            icon={<PencilIcon />}
            label="Edit"
            disabled={!editable(message.id)}
            onClick={() => actions.edit(message.id)}
          />
          <IconButton
            size="icon-xs"
            icon={<ArrowUpIcon />}
            label="Move up"
            disabled={at === 0}
            onClick={() => move(message.id, at - 1)}
          />
          <IconButton
            size="icon-xs"
            icon={<ArrowDownIcon />}
            label="Move down"
            disabled={at === queued.length - 1}
            onClick={() => move(message.id, at + 1)}
          />
          <IconButton
            size="icon-xs"
            icon={<Trash2Icon />}
            label="Remove"
            onClick={() => actions.remove(message.id)}
          />
        </li>
      ))}
    </ul>
  )
}
