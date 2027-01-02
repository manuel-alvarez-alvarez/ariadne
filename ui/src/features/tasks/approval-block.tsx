/**
 * What the user reads and answers while a task waits for its approval: the
 * report of the agent that passed the step, `Approve`, `Send back` with a note,
 * and `Changes`, which opens the Diff tab.
 *
 * It stands between the header of the panel and the part that scrolls, so the
 * two actions stay in view over a diff of any length. A long report scrolls in
 * a box of its own.
 */

import { CheckIcon, FileDiffIcon, Undo2Icon } from "lucide-react"
import { useId, useState } from "react"

import type { Host, TaskDto, WorkflowStepDto } from "@/api"
import { Markdown } from "@/components/markdown"
import { Button } from "@/components/ui/button"
import { Field, FieldError, FieldLabel } from "@/components/ui/field"
import { Textarea } from "@/components/ui/textarea"
import { cn, describeError } from "@/lib/format"
import { APPROVAL_META } from "./approval"
import { useApproveStep, useSendStepBack } from "./queries"
import { stepTitle } from "./steps"

export function ApprovalBlock({
  host,
  task,
  steps,
  onChanges,
}: {
  host: Host
  task: TaskDto
  steps: readonly WorkflowStepDto[]
  /** Open the Diff tab of the panel. */
  onChanges: () => void
}) {
  const approve = useApproveStep(host, task.id)
  const sendBack = useSendStepBack(host, task.id)
  const [writing, setWriting] = useState(false)
  const [note, setNote] = useState("")
  const [missing, setMissing] = useState(false)
  const noteId = useId()
  const pending = approve.isPending || sendBack.isPending
  const error = approve.error ?? sendBack.error
  const Icon = APPROVAL_META.icon

  function send() {
    const text = note.trim()
    setMissing(!text)
    if (!text) return
    approve.reset()
    sendBack.mutate(text)
  }

  return (
    <section
      aria-label="Approval"
      className={cn(
        "flex max-h-[50%] shrink-0 flex-col gap-2 rounded-lg border bg-card px-3 py-2.5 text-sm",
        APPROVAL_META.border,
      )}
    >
      <div className="flex flex-wrap items-center gap-2">
        <p className="flex min-w-0 flex-1 items-center gap-2 font-medium">
          <Icon className={cn("size-4 shrink-0", APPROVAL_META.text)} aria-hidden />
          <span className="min-w-0 break-words">
            {stepTitle(steps, task.step ?? "")} waits for your approval
          </span>
        </p>
        <Button variant="link" size="sm" onClick={onChanges}>
          <FileDiffIcon aria-hidden />
          Changes
        </Button>
        <Button
          variant="outline"
          size="sm"
          aria-expanded={writing}
          disabled={pending}
          onClick={() => setWriting(!writing)}
        >
          <Undo2Icon aria-hidden />
          Send back
        </Button>
        <Button
          size="sm"
          disabled={pending}
          onClick={() => {
            sendBack.reset()
            approve.mutate()
          }}
        >
          <CheckIcon aria-hidden />
          Approve
        </Button>
      </div>
      {error ? (
        <p role="alert" className="text-status-danger-fg">
          {describeError(error)}
        </p>
      ) : null}
      {writing ? (
        <form
          className="flex flex-col gap-2"
          onSubmit={(event) => {
            event.preventDefault()
            send()
          }}
        >
          <Field data-invalid={missing || undefined}>
            <FieldLabel htmlFor={noteId}>What must change?</FieldLabel>
            <Textarea
              id={noteId}
              autoFocus
              value={note}
              rows={3}
              className="max-h-32"
              aria-invalid={missing || undefined}
              disabled={pending}
              onChange={(event) => {
                setNote(event.target.value)
                setMissing(false)
              }}
            />
            {missing ? <FieldError>A note is required.</FieldError> : null}
          </Field>
          <Button type="submit" size="sm" className="self-end" disabled={pending}>
            Send note
          </Button>
        </form>
      ) : null}
      {task.reason ? (
        <div data-approval-report className="max-h-48 min-h-0 overflow-y-auto text-xs">
          <Markdown>{task.reason}</Markdown>
        </div>
      ) : null}
    </section>
  )
}
