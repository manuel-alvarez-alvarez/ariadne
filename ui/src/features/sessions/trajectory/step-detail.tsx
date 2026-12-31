/**
 * One step of a turn: its row, and its detail, which a click, Enter or Space
 * on the row opens under it. The same action closes it.
 *
 * The detail draws by the kind of the step. A tool call reads its typed
 * detail from `GET /v1/sessions/{id}/trajectory/items/{item_id}` (trajectory), again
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
 * A subagent step is one summary row that opens the subagent's tab (sessions-terminals-and-logs,
 * "Strip of subagent links"). Its row has a cancel control where the agent permits it.
 *
 * The controls come first and the content second, so they are in reach with
 * no scroll through a long text. Each code section has one frame and its own
 * Copy. A long text shows a part of its lines and a control that shows the
 * rest in place (`fold`). `Raw` reads the call again with `raw=true` and
 * shows the raw input and the raw output: no raw data shows without it.
 */

import { keepPreviousData, useQuery } from "@tanstack/react-query"
import { BracesIcon, ChevronDownIcon, ChevronRightIcon, CopyIcon, PackageIcon } from "lucide-react"
import { Fragment, useMemo, useState } from "react"
import { toast } from "sonner"

import { api, type Host, qk, type StepDto, unwrap } from "@/api"
import { CodeBlock } from "@/components/code-block"
import { IconButton } from "@/components/icon-button"
import { Markdown } from "@/components/markdown"
import { Button } from "@/components/ui/button"
import { copyText } from "@/lib/clipboard"
import { cn, describeError } from "@/lib/format"
import { languageLabel } from "@/lib/highlight"
import { wholeJson } from "@/lib/whole-json"

import { DiffEditor } from "../../tasks/diff-editor"
import { parseUnifiedDiff } from "../../tasks/diff-parse"
import { MediaBlocks } from "./content-blocks"
import { type PermissionStep, permissionAnswer } from "./notices"
import { detailFoldId, useRowFold } from "./row-folds"
import { SideBySideDiff } from "./side-diff"
import { StepRow } from "./step-row"
import { contentText } from "./store"

type ToolStep = Extract<StepDto, { type: "tool_call" }>
type CompactionStep = Extract<StepDto, { type: "compaction" }>
type SubagentStep = Extract<StepDto, { type: "subagent" }>
type ToolDetail = NonNullable<Awaited<ReturnType<typeof readDetail>>>["detail"]
type CommandDetail = Omit<Extract<ToolDetail, { type: "command" }>, "type">
type DiffFileDetail = Extract<ToolDetail, { type: "diff" }>["files"][number]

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
    <div data-item={`step:${step.id}`}>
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
          className="mt-2 ml-4 rounded-md px-1 py-1"
        >
          {answer ? (
            <p data-permission-answer className="mb-1 font-mono text-xs text-muted-foreground">
              {answer}
            </p>
          ) : null}
          <StepBody host={host} sessionId={sessionId} step={step} />
        </div>
      ) : null}
    </div>
  )
}

/** The content of a step by its kind. */
function StepBody({ host, sessionId, step }: { host: Host; sessionId: string; step: StepDto }) {
  if (step.type === "tool_call") return <ToolBody host={host} sessionId={sessionId} step={step} />
  // A subagent opens its tab, not a detail.
  if (step.type === "subagent") return null
  return (
    <div className="space-y-1.5">
      <PlainBody host={host} step={step} fold />
    </div>
  )
}

/** `Raw` of a tool call, above the content. */
function Controls({ raw, onRaw }: { raw?: boolean; onRaw?: () => void }) {
  if (!onRaw) return null
  return (
    <div className="flex items-center gap-1">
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

function ToolBody({ host, sessionId, step }: { host: Host; sessionId: string; step: ToolStep }) {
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
  const input = generic ? rawRead.data?.raw?.input : undefined
  return (
    <div className="space-y-1.5">
      <Controls raw={raw} onRaw={() => setRaw((was) => !was)} />
      {detail.data ? (
        <>
          <DetailView
            host={host}
            detail={detail.data.detail}
            input={input}
            terminal={detail.data.terminal}
            fold
          />
          {detail.data.terminal ? <CommandView command={detail.data.terminal} fold /> : null}
        </>
      ) : detail.isError ? (
        <ReadError what="the detail" error={detail.error} />
      ) : (
        <Loading what="the detail" />
      )}
      <div className="space-y-1.5 empty:hidden">
        {raw ? (
          rawRead.data ? (
            <>
              <Section name="raw input" code={json(rawRead.data.raw?.input)} language="json" fold />
              <Section
                name="raw output"
                code={json(rawRead.data.raw?.output)}
                language="json"
                fold
              />
            </>
          ) : rawRead.isError ? (
            <ReadError what="the raw data" error={rawRead.error} />
          ) : (
            <Loading what="the raw data" />
          )
        ) : null}
      </div>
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
  terminal,
  fold,
}: {
  host: Host
  detail: ToolDetail
  input?: unknown
  /** The terminal of the call, which draws under this view. */
  terminal?: CommandDetail | null
  fold: boolean
}) {
  switch (detail.type) {
    case "command":
      return <CommandView command={detail} fold={fold} />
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
      ) : terminal ? null : (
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
      if (!text && detail.content.length === 0 && input == null) return terminal ? null : <Empty />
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

/** A command and what it gave back. */
function CommandView({ command, fold }: { command: CommandDetail; fold: boolean }) {
  return (
    <>
      <Section name="command" code={command.command} language="shell" fold={fold} />
      <CommandFacts cwd={command.cwd} exitCode={command.exit_code} signal={command.signal} />
      {command.output ? (
        <Section
          name={command.truncated ? "output (its end)" : "output"}
          code={command.output}
          fold={fold}
          keep="end"
        />
      ) : null}
    </>
  )
}

/** Where a command ran and how it ended, in one line. */
function CommandFacts({
  cwd,
  exitCode,
  signal,
}: {
  cwd?: string | null
  exitCode?: number | null
  signal?: string | null
}) {
  const facts = [
    cwd ? `in ${cwd}` : null,
    exitCode != null ? `exit code ${exitCode}` : null,
    signal ? `signal ${signal}` : null,
  ].filter((fact) => fact !== null)
  if (facts.length === 0) return null
  return (
    <p className="px-2 font-mono text-xs text-muted-foreground">
      {facts.map((fact, index) => (
        <Fragment key={fact}>
          {index > 0 ? <span aria-hidden> · </span> : null}
          <span>{fact}</span>
        </Fragment>
      ))}
    </p>
  )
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
      <Markdown fullText={folded.hidden > 0 ? text : undefined}>{folded.text}</Markdown>
      <FoldControl folded={folded} />
    </div>
  )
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
  /**
   * Hide untrusted markers and highlight what they enclose (desktop-app,
   * "Highlight of untrusted prose").
   */
  marked?: boolean
  /** Show a part of a long text and a control for the rest. */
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

/**
 * The lines a folded text keeps: an output keeps its last 12, the rest their first 24
 * (sessions-terminals-and-logs, "Kept lines of a folded output",
 * "Kept lines of a folded diff, file or JSON").
 */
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
      data-fold-control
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
      <div className="@container">
        {/* A narrow pane shows the current diff; a wide one shows both sides (desktop-app,
            "Edit in two columns on a wide pane"). */}
        <div className="@3xl:hidden">
          <DiffEditor file={parsed} wrap />
        </div>
        <div className="hidden @3xl:block">
          <SideBySideDiff file={parsed} />
        </div>
      </div>
      <FoldControl folded={folded} />
    </div>
  )
}

/** The control that cancels a running subagent, where the agent permits it. */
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
      return <CompactionBody host={host} step={step} fold={fold} />
  }
}

/**
 * The body of a compaction: its error, else its summary as Markdown with its
 * other blocks (desktop-app, "Summary of a finished compaction"). Nothing when it has neither, as
 * before.
 */
function CompactionBody({ host, step, fold }: { host: Host; step: CompactionStep; fold: boolean }) {
  if (step.error) return <MarkdownSection name="error" text={step.error} fold={fold} />
  const text = contentText(step.summary).trim()
  const media = step.summary.some((block) => block.type !== "text")
  if (!text && !media) return <Empty />
  return (
    <>
      {text ? <MarkdownSection name="summary" text={text} fold={fold} /> : null}
      <MediaBlocks host={host} blocks={step.summary} />
    </>
  )
}

/**
 * The line of a finished compaction with a summary. The line keeps its text,
 * and `aria-expanded` opens the summary under it (desktop-app,
 * "Line of a compaction with a summary").
 */
export function SummaryLine({ host, step }: { host: Host; step: CompactionStep }) {
  const [open, toggle] = useRowFold(detailFoldId(step.id))
  return (
    <div data-notice="compaction" data-step-id={step.id} className="min-w-0">
      <button
        type="button"
        aria-expanded={open}
        onClick={toggle}
        className={cn(
          "flex w-full min-h-7 min-w-0 cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left font-mono text-xs text-muted-foreground outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/50",
          open && "bg-muted/40",
        )}
      >
        {open ? (
          <ChevronDownIcon aria-hidden className="size-3.5 shrink-0" />
        ) : (
          <ChevronRightIcon aria-hidden className="size-3.5 shrink-0" />
        )}
        <PackageIcon aria-hidden className="size-3 shrink-0" />
        <span className="min-w-0 break-words">Compacted the context</span>
      </button>
      {open ? (
        <div data-step-detail={step.id} className="mt-2 ml-4 px-1">
          <CompactionBody host={host} step={step} fold />
        </div>
      ) : null}
    </div>
  )
}

/** Markdown with no frame of its own, folded by lines. */
function FoldedMarkdown({ text, fold }: { text: string; fold: boolean }) {
  const folded = useFold(text, "start", fold)
  return (
    <>
      <Markdown fullText={folded.hidden > 0 ? text : undefined}>{folded.text}</Markdown>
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
