/**
 * What an Ariadne review of any open request runs on (029): the
 * model and effort, and the skills beside `pr-reviewer`, picked by the user
 * rather than taken off the repository — the review is theirs to ask for.
 *
 * `pr-reviewer` is the review session's own playbook, so it is shown on and
 * cannot be turned off, and it is the whole of what a review starts with;
 * any skill a task agent is staffed on can join it.
 */

import { useQuery } from "@tanstack/react-query"
import { BotIcon } from "lucide-react"
import { type RefObject, useEffect, useState } from "react"

import type { Host, PullRequestDto } from "@/api"
import { ErrorState } from "@/components/error-state"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { PinPicker } from "@/features/models/pin-picker"
import { modelsQueryOptions } from "@/features/models/queries"
import { skillsQueryOptions } from "@/features/skills/queries"
import { cn } from "@/lib/format"

import { useAskReview } from "./queries"
import { useReviewTargets } from "./review-hosts"

/** The review session's own playbook: always loaded, never picked. */
const PLAYBOOK = "pr-reviewer"

/** What the skills start as beside the playbook: none. */
const DEFAULT_SKILLS: string[] = []

export function StartReviewDialog({
  pull,
  host,
  open,
  canStart = true,
  finalFocus,
  onOpenChange,
  onStarted,
}: {
  pull: PullRequestDto
  /** The host the request is listed on: where the work starts unless another is picked. */
  host: Host
  open: boolean
  /** No host holds the work yet, so a start adds no second session. */
  canStart?: boolean
  finalFocus?: RefObject<HTMLButtonElement | null>
  onOpenChange: (open: boolean) => void
  /** The review was asked for on `host`, which answered with the request: the dialog has closed itself. */
  onStarted?: (host: Host, started: PullRequestDto) => void
}) {
  const targets = useReviewTargets(pull, host, open)
  const [chosen, setChosen] = useState<Host | null>(null)
  const target = targets.find((each) => each.host === chosen) ?? targets[0]
  const models = useQuery({
    ...modelsQueryOptions(target?.host ?? host),
    enabled: open && !!target,
  })
  const skills = useQuery({ ...skillsQueryOptions(), enabled: open })
  const ask = useAskReview()
  const [pin, setPin] = useState({ model: "", effort: "" })
  const [picked, setPicked] = useState<string[]>(DEFAULT_SKILLS)

  // Every open starts afresh: the last pick asked for, or nothing.
  useEffect(() => {
    if (!open) return
    setPin({ model: pull.review_model ?? "", effort: pull.review_effort ?? "" })
    setChosen(null)
    setPicked(pull.review_skills?.length ? pull.review_skills : DEFAULT_SKILLS)
    ask.reset()
  }, [open, pull.review_model, pull.review_effort, pull.review_skills, ask.reset])

  const offered = (skills.data ?? []).filter(
    (skill) => skill.seat === "task" && skill.name !== PLAYBOOK && skill.name !== "pr-babysit",
  )

  function toggle(name: string) {
    setPicked((current) =>
      current.includes(name) ? current.filter((each) => each !== name) : [...current, name],
    )
  }

  function start() {
    if (!canStart || !target) return
    ask.mutate(
      {
        host: target.host,
        repository_id: target.repository_id,
        number: pull.number,
        asked: true,
        model: pin.model,
        effort: pin.effort || undefined,
        skills: picked,
      },
      {
        onSuccess: (started) => {
          onOpenChange(false)
          onStarted?.(target.host, started)
        },
      },
    )
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg" finalFocus={finalFocus}>
        <DialogHeader>
          <DialogTitle>Start an Ariadne review</DialogTitle>
          <DialogDescription>
            An agent reviews #{pull.number} at its head, and again on every push. It posts its
            findings as a comment in your name; the approval stays yours.
          </DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-5 py-2">
          <Field>
            <FieldLabel htmlFor="review-pin">Model</FieldLabel>
            <PinPicker
              host={target?.host ?? host}
              // One host is no choice: the picker offers hosts once there are two.
              hosts={targets.length > 1 ? targets.map((each) => ({ host: each.host })) : undefined}
              id="review-pin"
              label="Model"
              model={pin.model}
              effort={pin.effort}
              onChange={(next) => {
                // A model of one host is not offered on another.
                setChosen(next.host)
                setPin({ model: next.model, effort: next.effort })
              }}
              models={models.data}
            />
            <FieldDescription>What the reviewer runs on, and at which effort.</FieldDescription>
          </Field>
          <Field>
            <FieldLabel>Skills</FieldLabel>
            {/* biome-ignore lint/a11y/useSemanticElements: a fieldset groups form controls of a form, and this dialog submits none */}
            <div className="flex flex-wrap gap-1.5" role="group" aria-label="Skills">
              <SkillChip name={PLAYBOOK} pressed disabled />
              {offered.map((skill) => (
                <SkillChip
                  key={skill.name}
                  name={skill.name}
                  hint={skill.summary}
                  pressed={picked.includes(skill.name)}
                  onClick={() => toggle(skill.name)}
                />
              ))}
            </div>
            <FieldDescription>
              {PLAYBOOK} is the reviewer's own playbook and is always loaded.
            </FieldDescription>
          </Field>
          {ask.error ? <ErrorState title="Could not start the review" error={ask.error} /> : null}
        </div>
        <DialogFooter>
          <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
          <Button
            disabled={!target || !pin.model || !canStart}
            pending={ask.isPending}
            onClick={start}
          >
            <BotIcon />
            Start review
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function SkillChip({
  name,
  hint,
  pressed,
  disabled = false,
  onClick,
}: {
  name: string
  hint?: string
  pressed: boolean
  disabled?: boolean
  onClick?: () => void
}) {
  return (
    <button
      type="button"
      aria-pressed={pressed}
      disabled={disabled}
      title={hint}
      onClick={onClick}
      className={cn(
        "rounded-full border px-2.5 py-0.5 font-mono text-xs transition-colors",
        "focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none",
        pressed
          ? "border-primary/40 bg-primary/10 text-foreground"
          : "border-border text-muted-foreground hover:bg-muted hover:text-foreground",
        disabled && "cursor-default opacity-80",
      )}
    >
      {name}
    </button>
  )
}
