/**
 * One step of a turn: its row, and its detail, which a click, Enter or Space
 * on the row opens under it. The same action closes it.
 *
 * The detail draws by the kind of the step. A tool call reads its typed
 * detail from `GET /v1/sessions/{id}/trajectory/items/{item_id}` (040), again
 * at each new `detail_rev`, so an open step of a running call shows new
 * progress:
 *
 * - a command shows the command and its output;
 * - an edit shows each file's diff in the task diff viewer, with line
 *   numbers and language colours;
 * - a read shows the file with its language and its line numbers;
 * - a search and a fetch show the query or the URL, and the result;
 * - any other call shows its content blocks.
 *
 * A subagent step opens to its own steps, from the steps route of its turn,
 * each a row that opens in place. Its row has a cancel control where the
 * agent permits it.
 *
 * The controls come first and the content second, so they are in reach with
 * no scroll through a long text. Each code section has one frame and its own
 * Copy. A long text shows a part of its lines and a control that shows the
 * rest in place (`fold`); the full view shows it whole. `Open` shows the step
 * whole in the full view, and `Raw` reads the call again with `raw=true` and
 * shows the raw input and the raw output: no raw data shows without it.
 */

import { keepPreviousData, useQuery } from "@tanstack/react-query"
import { BracesIcon, CopyIcon, Maximize2Icon } from "lucide-react"
import { useEffect, useMemo, useRef, useState } from "react"
import { toast } from "sonner"

import { api, type Host, qk, type StepDto, unwrap } from "@/api"
import { CodeBlock } from "@/components/code-block"
import { IconButton } from "@/components/icon-button"
import { Markdown } from "@/components/markdown"
import { Button } from "@/components/ui/button"
import { copyText } from "@/lib/clipboard"
import { describeError } from "@/lib/format"
import { languageLabel } from "@/lib/highlight"
import { wholeJson } from "@/lib/whole-json"

import { DiffEditor } from "../../tasks/diff-editor"
import { parseUnifiedDiff } from "../../tasks/diff-parse"
import { MediaBlocks } from "./content-blocks"
import { useChildSteps, useFullView } from "./full-view-context"
import { type PermissionStep, permissionAnswer } from "./notices"
import { detailFoldId, useRowFold } from "./row-folds"
import { mergeInOrder } from "./run-order"
import { StepRow } from "./step-row"
import { childSteps, contentText } from "./store"
import { useStreamGrowth } from "./stream-growth"

type ToolStep = Extract<StepDto, { type: "tool_call" }>
type SubagentStep = Extract<StepDto, { type: "subagent" }>
type ToolDetail = NonNullable<Awaited<ReturnType<typeof readDetail>>>["detail"]
type DiffFileDetail = Extract<ToolDetail, { type: "diff" }>["files"][number]

/** How many steps of a subagent its detail reads. */
const SUBAGENT_STEPS = 200

export function StepDetail({
  host,
  sessionId,
  step,
  now,
  permission,
}: {
  host: Host
  sessionId: string
  step: StepDto
  /** Now, as an ISO instant, for the clock of what still runs. */
  now: string
  permission?: PermissionStep
}) {
  const [open, toggle] = useRowFold(detailFoldId(step.id))
  const answer = permission ? permissionAnswer(permission) : undefined
  return (
    <div>
      <div className="flex min-w-0 items-center gap-1">
        <StepRow step={step} now={now} permission={permission} open={open} onToggle={toggle} />
        {step.type === "subagent" && step.can_cancel ? (
          <CancelSubagent host={host} sessionId={sessionId} step={step} />
        ) : null}
      </div>
      {open ? (
        <div
          data-step-detail={step.id}
          // The detail scrolls with the transcript, never in a box of its own.
          className="mt-0.5 mb-1 ml-4 rounded-md px-1 py-1"
        >
          {answer ? (
            <p data-permission-answer className="mb-1 font-mono text-xs text-muted-foreground">
              {answer}
            </p>
          ) : null}
          <StepBody host={host} sessionId={sessionId} step={step} now={now} />
        </div>
      ) : null}
    </div>
  )
}

/** The content of a step by its kind, then its controls. `full` is the full view's. */
export function StepBody({
  host,
  sessionId,
  step,
  now,
  full = false,
}: {
  host: Host
  sessionId: string
  step: StepDto
  now: string
  full?: boolean
}) {
  if (step.type === "tool_call")
    return <ToolBody host={host} sessionId={sessionId} step={step} full={full} />
  if (step.type === "subagent")
    return <SubagentBody host={host} sessionId={sessionId} step={step} now={now} full={full} />
  return (
    <div className="space-y-1.5">
      <Controls step={step} full={full} />
      <PlainBody host={host} step={step} fold={!full} />
    </div>
  )
}

/** `Open` and, for a tool call, `Raw`: above the content. */
function Controls({
  step,
  full,
  raw,
  onRaw,
}: {
  step: StepDto
  full: boolean
  raw?: boolean
  onRaw?: () => void
}) {
  const view = useFullView()
  const open = !full && view !== null
  if (!open && !onRaw) return null
  return (
    <div className="flex items-center gap-1">
      {open ? (
        <IconButton
          size="icon-xs"
          icon={<Maximize2Icon />}
          label="Open"
          onClick={(event) => view.show(step, event.currentTarget)}
        />
      ) : null}
      {onRaw ? (
        <IconButton
          size="icon-xs"
          variant={raw ? "secondary" : "outline"}
          icon={<BracesIcon />}
          label="Raw"
          aria-pressed={raw}
          onClick={onRaw}
        />
      ) : null}
    </div>
  )
}

function readDetail(host: Host, sessionId: string, itemId: string, raw: boolean) {
  return unwrap(
    api(host).GET("/v1/sessions/{id}/trajectory/items/{item_id}", {
      params: { path: { id: sessionId, item_id: itemId }, query: raw ? { raw: true } : {} },
    }),
  )
}

function ToolBody({
  host,
  sessionId,
  step,
  full,
}: {
  host: Host
  sessionId: string
  step: ToolStep
  full: boolean
}) {
  const [raw, setRaw] = useState(false)
  const detail = useQuery({
    queryKey: qk.sessions.trajectoryItem(host, sessionId, step.id, step.detail_rev, false),
    queryFn: () => readDetail(host, sessionId, step.id, false),
    placeholderData: keepPreviousData,
  })
  // A generic call's input is only in the raw read, and it shows above the output.
  const generic = detail.data?.detail.type === "generic"
  const rawRead = useQuery({
    queryKey: qk.sessions.trajectoryItem(host, sessionId, step.id, step.detail_rev, true),
    queryFn: () => readDetail(host, sessionId, step.id, true),
    placeholderData: keepPreviousData,
    enabled: raw || generic,
  })
  // The read at a new `detail_rev` is output of the stream.
  useStreamGrowth(detail.data)
  // The raw read at a new `detail_rev` grows a visible raw result on its own,
  // when Raw was open before the revision came. Opening Raw is the reader's own.
  const rawOpenedAt = useRef<number | undefined>(undefined)
  if (!raw) rawOpenedAt.current = undefined
  else if (rawOpenedAt.current === undefined) rawOpenedAt.current = step.detail_rev
  // The read that answers a revision of the stream is output even as the first.
  const superseded = raw && step.detail_rev !== rawOpenedAt.current && !rawRead.isPlaceholderData
  useStreamGrowth(superseded ? rawRead.data : undefined, true)
  const input = generic ? rawRead.data?.raw?.input : undefined
  return (
    <div className="space-y-1.5">
      <Controls step={step} full={full} raw={raw} onRaw={() => setRaw((was) => !was)} />
      {detail.data ? (
        <DetailView host={host} detail={detail.data.detail} input={input} fold={!full} />
      ) : detail.isError ? (
        <ReadError what="the detail" error={detail.error} />
      ) : (
        <Loading what="the detail" />
      )}
      {raw ? (
        rawRead.data ? (
          <>
            <Section
              name="raw input"
              code={json(rawRead.data.raw?.input)}
              language="json"
              fold={!full}
            />
            <Section
              name="raw output"
              code={json(rawRead.data.raw?.output)}
              language="json"
              fold={!full}
            />
          </>
        ) : rawRead.isError ? (
          <ReadError what="the raw data" error={rawRead.error} />
        ) : (
          <Loading what="the raw data" />
        )
      ) : null}
    </div>
  )
}

function json(value: unknown): string {
  return value === undefined ? "null" : JSON.stringify(value, null, 2)
}

function DetailView({
  host,
  detail,
  input,
  fold,
}: {
  host: Host
  detail: ToolDetail
  input?: unknown
  fold: boolean
}) {
  switch (detail.type) {
    case "command":
      return (
        <>
          <Section name="command" code={detail.command} language="shell" fold={fold} />
          {detail.cwd || (detail.exit_code !== null && detail.exit_code !== undefined) ? (
            <p className="px-2 font-mono text-xs text-muted-foreground">
              {detail.cwd ? <span>in {detail.cwd}</span> : null}
              {detail.cwd && detail.exit_code != null ? <span aria-hidden> · </span> : null}
              {detail.exit_code != null ? <span>exit code {detail.exit_code}</span> : null}
            </p>
          ) : null}
          {detail.output ? (
            <Section
              name={detail.truncated ? "output (its end)" : "output"}
              code={detail.output}
              fold={fold}
              keep="end"
            />
          ) : null}
        </>
      )
    case "diff":
      return (
        <>
          {detail.files.map((file) => (
            <DiffFileView key={file.path} file={file} fold={fold} />
          ))}
        </>
      )
    case "file":
      return detail.text != null ? (
        <Section
          name={detail.path ?? "file"}
          code={detail.text}
          language={detail.language ?? undefined}
          firstLine={detail.line ?? 1}
          fold={fold}
        />
      ) : (
        <Empty />
      )
    case "search":
      return (
        <>
          {detail.query ? <Section name="query" code={detail.query} fold={fold} /> : null}
          {detail.text ? <Section name="result" code={detail.text} fold={fold} /> : null}
        </>
      )
    case "fetch":
      return (
        <>
          {detail.url ? <Section name="url" code={detail.url} fold={fold} /> : null}
          {detail.text ? <TextSection name="result" text={detail.text} fold={fold} /> : null}
        </>
      )
    case "generic": {
      const text = contentText(detail.content)
      if (!text && detail.content.length === 0 && input == null) return <Empty />
      return (
        <>
          {input != null ? (
            <Section name="input" code={json(input)} language="json" marked fold={fold} />
          ) : null}
          {text ? <TextSection name="output" text={text} fold={fold} /> : null}
          <MediaBlocks host={host} blocks={detail.content} />
        </>
      )
    }
  }
}

/** Text by its kind: indented JSON where it parses whole as JSON, else Markdown. */
function TextSection({ name, text, fold }: { name: string; text: string; fold: boolean }) {
  const indented = wholeJson(text)
  if (indented !== undefined)
    return <Section name={name} code={indented} language="json" fold={fold} />
  return <MarkdownSection name={name} text={text} fold={fold} />
}

/** A section of Markdown, in the frame of a code section. */
function MarkdownSection({ name, text, fold }: { name: string; text: string; fold: boolean }) {
  const folded = useFold(text, "start", fold)
  return (
    <div data-section={name} className="rounded-md border border-border/60 px-2 pt-0.5 pb-1.5">
      <div className="text-[11px] text-muted-foreground">{name}</div>
      <Markdown copies={folded.hidden > 0 ? fencedBlocks(text) : undefined}>{folded.text}</Markdown>
      <FoldControl folded={folded} />
    </div>
  )
}

/** Blockquote markers, then a list marker, before a fence or one of its lines. */
const FENCE_PREFIX = /^((?:\s*>)*)(\s*)((?:[-*+]|\d+[.)])\s+)?/

/**
 * The text of each fenced code block of a Markdown text, in order, so Copy takes a block a fold
 * cut. A fence inside a blockquote or a list item counts, without its markers or indent.
 */
function fencedBlocks(markdown: string): string[] {
  const blocks: string[] = []
  let open: { mark: string; indent: number; lines: string[] } | undefined
  for (const line of markdown.split("\n")) {
    const prefix = FENCE_PREFIX.exec(line)
    const rest = line.slice(prefix?.[0].length ?? 0)
    const mark = /^(`{3,}|~{3,})/.exec(rest)?.[1]
    if (!open) {
      if (mark && prefix) {
        const indent = (prefix[2]?.length ?? 0) + (prefix[3]?.length ?? 0)
        open = { mark, indent, lines: [] }
      }
    } else if (
      mark &&
      mark[0] === open.mark[0] &&
      mark.length >= open.mark.length &&
      rest.trim() === mark
    ) {
      blocks.push(open.lines.join("\n"))
      open = undefined
    } else {
      const unquoted = line.replace(/^(?:\s*>\s?)*/, "")
      const lead = /^ */.exec(unquoted)?.[0].length ?? 0
      open.lines.push(unquoted.slice(Math.min(lead, open.indent)))
    }
  }
  if (open) blocks.push(open.lines.join("\n"))
  return blocks
}

/** One code section: its own frame, its name, its language and its Copy. */
function Section({
  name,
  code,
  language,
  firstLine,
  marked,
  fold,
  keep = "start",
}: {
  name: string
  code: string
  language?: string
  firstLine?: number
  /** Hide untrusted markers and highlight what they enclose (rule 114). */
  marked?: boolean
  /** Show a part of a long text and a control for the rest; the full view shows it whole. */
  fold: boolean
  /** Which end of a long text the fold keeps: an output keeps its end. */
  keep?: "start" | "end"
}) {
  const folded = useFold(code, keep, fold)
  return (
    <div data-section={name} className="rounded-md border border-border/60 px-2 pt-0.5 pb-1.5">
      {keep === "end" ? <FoldControl folded={folded} /> : null}
      <CodeBlock
        caption={name}
        code={folded.text}
        copy={code}
        language={language}
        firstLine={firstLine}
        marked={marked}
      />
      {keep === "start" ? <FoldControl folded={folded} /> : null}
    </div>
  )
}

/** The lines a folded text keeps: an output keeps its last 12, the rest their first 24 (008, rule 51). */
const KEEP_END_LINES = 12
const KEEP_START_LINES = 24

interface Folded {
  /** The text to draw: the whole text, or the lines the fold keeps. */
  text: string
  /** How many lines the fold leaves out; zero once shown whole. */
  hidden: number
  keep: "start" | "end"
  showWhole: () => void
}

/** A long text folded by lines, shown whole in place by `showWhole`. */
function useFold(text: string, keep: "start" | "end", fold: boolean): Folded {
  const [whole, setWhole] = useState(false)
  const showWhole = () => setWhole(true)
  const limit = keep === "end" ? KEEP_END_LINES : KEEP_START_LINES
  const lines = text.split("\n")
  if (lines.at(-1) === "") lines.pop()
  if (!fold || whole || lines.length <= limit) return { text, hidden: 0, keep, showWhole }
  const kept = keep === "end" ? lines.slice(-limit) : lines.slice(0, limit)
  return { text: kept.join("\n"), hidden: lines.length - limit, keep, showWhole }
}

/** The control that shows the lines a fold left out, with their count. */
function FoldControl({ folded }: { folded: Folded }) {
  if (folded.hidden === 0) return null
  const lines = folded.hidden === 1 ? "1 line" : `${folded.hidden} lines`
  return (
    <Button
      size="xs"
      variant="ghost"
      className="font-mono text-muted-foreground"
      onClick={folded.showWhole}
    >
      Show {lines} {folded.keep === "end" ? "before" : "more"}
    </Button>
  )
}

/** The change of one file in the task diff viewer, under one frame with its path and its Copy. */
function DiffFileView({ file, fold }: { file: DiffFileDetail; fold: boolean }) {
  const folded = useFold(file.unified, "start", fold)
  const parsed = useMemo(
    () => parseUnifiedDiff(`diff --git a/${file.path} b/${file.path}\n${folded.text}`).files[0],
    [file.path, folded.text],
  )
  if (!parsed || parsed.hunks.length === 0)
    return (
      <div
        data-section={file.path}
        className="rounded-md border border-border/60 px-2 pt-0.5 pb-1.5"
      >
        <CodeBlock caption={file.path} code={folded.text} copy={file.unified} diff />
        <FoldControl folded={folded} />
      </div>
    )
  const copy = `Copy the diff of ${file.path}`
  return (
    <div data-section={file.path} className="overflow-hidden rounded-md border border-border/60">
      <div className="flex items-center gap-2 px-2 py-0.5 font-mono text-[11px] text-muted-foreground">
        <span className="min-w-0 flex-1 truncate">
          {file.path}
          {file.language ? <span aria-hidden> · </span> : null}
          {file.language ? <span>{languageLabel(file.language)}</span> : null}
        </span>
        <Button
          type="button"
          size="icon-xs"
          variant="ghost"
          className="size-5"
          aria-label={copy}
          title={copy}
          onClick={() =>
            void copyText(file.unified).then((copied) =>
              copied ? toast.success("Diff copied") : toast.error("Could not copy the diff"),
            )
          }
        >
          <CopyIcon />
        </Button>
      </div>
      <DiffEditor file={parsed} wrap />
      <FoldControl folded={folded} />
    </div>
  )
}

/** The steps of a subagent, each a row that opens in place. */
function readSubagentSteps(host: Host, sessionId: string, step: SubagentStep, before?: string) {
  return unwrap(
    api(host).GET("/v1/sessions/{id}/trajectory/turns/{turn_id}/steps", {
      params: {
        path: { id: sessionId, turn_id: step.turn_id },
        query: {
          subagent: step.subagent_id,
          limit: SUBAGENT_STEPS,
          ...(before === undefined ? {} : { before }),
        },
      },
    }),
  )
}

/** The older pages of a subagent's steps that `Show N earlier` read, and how many remain before them. */
interface OlderSteps {
  steps: StepDto[]
  earlier: number
}

/**
 * The steps of a subagent, each a row that opens in place. The newest page
 * is read again at each new step of the subagent, and the live version of a
 * step that the stream brought wins over the page's, so a running child
 * call shows its new `detail_rev`. `Show N earlier` reads the page before
 * the first row.
 */
function SubagentBody({
  host,
  sessionId,
  step,
  now,
  full,
}: {
  host: Host
  sessionId: string
  step: SubagentStep
  now: string
  full: boolean
}) {
  const live = useChildSteps()
  const newest = useQuery({
    queryKey: qk.sessions.subagentSteps(
      host,
      sessionId,
      step.turn_id,
      step.subagent_id,
      step.activity.steps,
    ),
    queryFn: () => readSubagentSteps(host, sessionId, step),
    placeholderData: keepPreviousData,
  })
  const [older, setOlder] = useState<OlderSteps | null>(null)
  const [olderLoad, setOlderLoad] = useState<{ loading: boolean; error?: unknown }>({
    loading: false,
  })
  // Each newest page read stays: a step that a newer page moves past stays a row.
  const [held, setHeld] = useState<StepDto[]>([])
  useEffect(() => {
    if (newest.data) setHeld((now) => mergeInOrder(now, newest.data.steps))
  }, [newest.data])
  const read = useMemo(
    () => mergeInOrder(older?.steps ?? [], held, newest.data?.steps ?? []),
    [older, held, newest.data],
  )
  const steps = useMemo(
    () => withLive(read, childSteps(live, step.turn_id, step.subagent_id)),
    [read, live, step.turn_id, step.subagent_id],
  )
  // The daemon counts the steps before the first of its page: a row shown
  // before that one is not still to read.
  const base = older
    ? { first: older.steps[0]?.id, earlier: older.earlier }
    : {
        first: newest.data?.steps[0]?.id,
        earlier: newest.data?.earlier_steps ?? 0,
      }
  const before = base.first
  const shownBefore =
    before === undefined
      ? 0
      : Math.max(
          0,
          steps.findIndex((one) => one.id === before),
        )
  const earlier = Math.max(0, base.earlier - shownBefore)

  async function loadEarlier() {
    setOlderLoad({ loading: true })
    try {
      const page = await readSubagentSteps(host, sessionId, step, steps[0]?.id)
      setOlder((held) => ({
        steps: [...page.steps, ...(held?.steps ?? [])],
        earlier: page.earlier_steps,
      }))
      setOlderLoad({ loading: false })
    } catch (error) {
      setOlderLoad({ loading: false, error })
    }
  }

  return (
    <div className="space-y-1.5">
      {step.task ? (
        <div className="rounded-md border border-border/60 px-2 py-1 text-sm">
          <Markdown>{step.task}</Markdown>
        </div>
      ) : null}
      {newest.data ? (
        <>
          {earlier > 0 ? (
            <Button
              size="xs"
              variant="ghost"
              disabled={olderLoad.loading}
              onClick={() => void loadEarlier()}
              className="font-mono text-muted-foreground"
            >
              Show {earlier} earlier
            </Button>
          ) : null}
          {olderLoad.error ? <ReadError what="the earlier steps" error={olderLoad.error} /> : null}
          {steps.length > 0 ? (
            <ul aria-label={`Steps of ${step.title}`} className="space-y-0.5">
              {steps.map((one) => (
                <li key={one.id}>
                  <StepDetail host={host} sessionId={sessionId} step={one} now={now} />
                </li>
              ))}
            </ul>
          ) : (
            <p className="px-2 font-mono text-xs text-muted-foreground">No steps yet.</p>
          )}
        </>
      ) : newest.isError ? (
        <ReadError what="the steps" error={newest.error} />
      ) : (
        <Loading what="the steps" />
      )}
      <Controls step={step} full={full} />
    </div>
  )
}

/**
 * The steps read, at their live version where the stream has one. A live
 * step newer than the first row read joins them. An older one belongs to an
 * earlier page, which `Show N earlier` reads.
 */
function withLive(read: StepDto[], live: StepDto[]): StepDto[] {
  const shared = live.findIndex((one) => read.some((step) => step.id === one.id))
  // A live step before the first row read, which that row shares, is older than the page.
  const newer = shared > 0 && read[0]?.id === live[shared]?.id ? live.slice(shared) : live
  return mergeInOrder(read, newer)
}

function CancelSubagent({
  host,
  sessionId,
  step,
}: {
  host: Host
  sessionId: string
  step: SubagentStep
}) {
  const [pending, setPending] = useState(false)
  return (
    <Button
      size="xs"
      variant="ghost"
      disabled={pending}
      aria-label={`Cancel the subagent ${step.title}`}
      onClick={() => {
        setPending(true)
        unwrap(
          api(host).POST("/v1/sessions/{id}/console/cancel", {
            params: { path: { id: sessionId } },
            body: { subagent_id: step.subagent_id },
          }),
        )
          .catch((error) =>
            toast.error("Could not cancel the subagent", { description: describeError(error) }),
          )
          .finally(() => setPending(false))
      }}
    >
      Cancel
    </Button>
  )
}

/** The detail of a step that the trajectory carries whole. */
function PlainBody({
  host,
  step,
  fold,
}: {
  host: Host
  step: Exclude<StepDto, ToolStep | SubagentStep>
  fold: boolean
}) {
  switch (step.type) {
    case "message":
    case "thought":
      return (
        <div className="text-sm">
          <FoldedMarkdown text={contentText(step.content)} fold={fold} />
          <MediaBlocks host={host} blocks={step.content} />
        </div>
      )
    case "permission":
      return (
        <>
          <div className="px-2 text-sm">
            <FoldedMarkdown text={step.question} fold={fold} />
          </div>
          {step.tool.subject ? <Section name="call" code={step.tool.subject} fold={fold} /> : null}
          {step.answer ? (
            <p className="px-2 font-mono text-xs text-muted-foreground">
              answered {step.answer.label}
            </p>
          ) : null}
        </>
      )
    case "question":
      return (
        <div className="px-2 text-sm">
          <FoldedMarkdown text={step.question} fold={fold} />
          {step.options.length > 0 ? (
            <ul className="mt-1 list-disc pl-5 text-xs text-muted-foreground">
              {step.options.map((option) => (
                <li key={option.id}>{option.label}</li>
              ))}
            </ul>
          ) : null}
        </div>
      )
    case "note":
      return <MarkdownSection name={step.severity} text={step.text} fold={fold} />
    case "error":
      return (
        <>
          <MarkdownSection name="error" text={step.text} fold={fold} />
          {step.diagnosis ? (
            <MarkdownSection name="diagnosis" text={step.diagnosis} fold={fold} />
          ) : null}
        </>
      )
    case "compaction":
      return step.error ? <MarkdownSection name="error" text={step.error} fold={fold} /> : <Empty />
  }
}

/** Markdown with no frame of its own, folded by lines. */
function FoldedMarkdown({ text, fold }: { text: string; fold: boolean }) {
  const folded = useFold(text, "start", fold)
  return (
    <>
      <Markdown copies={folded.hidden > 0 ? fencedBlocks(text) : undefined}>{folded.text}</Markdown>
      <FoldControl folded={folded} />
    </>
  )
}

function Loading({ what }: { what: string }) {
  return <p className="px-2 font-mono text-xs text-muted-foreground">Loading {what}…</p>
}

function Empty() {
  return <p className="px-2 font-mono text-xs text-muted-foreground">Nothing to show.</p>
}

function ReadError({ what, error }: { what: string; error: unknown }) {
  return (
    <p role="alert" className="px-2 font-mono text-xs text-status-danger-fg">
      Could not read {what}: {describeError(error)}
    </p>
  )
}
