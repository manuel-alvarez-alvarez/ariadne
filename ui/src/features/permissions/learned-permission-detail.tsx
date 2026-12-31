/**
 * One learned row in a side panel of its own, opened from a row of the
 * Learned tab's table.
 *
 * Fetched fresh by id (`GET /v1/permissions/learned/{id}`) rather than handed
 * the row that was clicked, the way the session panel reads its own row again
 * rather than trusting the list's copy: the query key is the one
 * `learned_permission_updated` patches, so an update made elsewhere shows up
 * here without a round trip through the row that opened it.
 *
 * `tool_call` and `options` are shown pretty-printed, the whole request and
 * the choices it was given; `output` is read into its own facts — the label,
 * both probabilities, the danger, both thresholds, the cap and the risk tags
 * — and is `null` wherever the model was never called, which says so instead.
 */

import { useQuery } from "@tanstack/react-query"
import type { RefObject } from "react"
import { toast } from "sonner"

import type { LearnedPermissionDto } from "@/api"
import { CopyableId } from "@/components/copyable-id"
import { ErrorState } from "@/components/error-state"
import { Fact, FactList } from "@/components/fact-list"
import { StatusBadge } from "@/components/status-badge"
import { Badge } from "@/components/ui/badge"
import { OverlayHeader } from "@/components/ui/overlay-header"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Sheet, SheetContent } from "@/components/ui/sheet"
import { Skeleton } from "@/components/ui/skeleton"
import { When } from "@/components/when"
import { permissionModeLabel } from "@/features/repositories/permission-modes"
import { repositoriesQueryOptions } from "@/features/repositories/queries"
import { describeError, shortId } from "@/lib/format"

import { AI_LABEL_TEXT, AI_LABEL_TONE, parseAiOutput } from "./ai-output"
import { learnedPermissionQueryOptions, useUpdateLearnedPermission } from "./queries"
import { selectedOptionInfo } from "./request-summary"

const OUTCOME_TONE = {
  allow: "bg-status-done-soft text-status-done-fg",
  deny: "bg-status-danger-soft text-status-danger-fg",
} as const

export function LearnedPermissionDetail({
  id,
  onClose,
  finalFocus,
}: {
  id: string
  onClose: () => void
  finalFocus?: RefObject<HTMLElement | null>
}) {
  const learned = useQuery(learnedPermissionQueryOptions(id))

  return (
    <Sheet
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <SheetContent finalFocus={finalFocus} className="sm:max-w-lg" aria-describedby={undefined}>
        <OverlayHeader title={learned.data ? learned.data.tool_name : `Row ${shortId(id)}`} />

        {learned.isPending ? (
          <div className="space-y-3">
            <Skeleton className="h-8 w-48" />
            <Skeleton className="h-40 w-full" />
          </div>
        ) : learned.isError ? (
          <ErrorState
            title={`Could not load row ${shortId(id)}`}
            error={learned.error}
            onRetry={() => void learned.refetch()}
          />
        ) : (
          <LearnedPermissionDetailView learned={learned.data} />
        )}
      </SheetContent>
    </Sheet>
  )
}

function LearnedPermissionDetailView({ learned }: { learned: LearnedPermissionDto }) {
  const repositories = useQuery(repositoriesQueryOptions("local"))
  const update = useUpdateLearnedPermission()

  const repositoryPath =
    repositories.data?.find((repository) => repository.id === learned.repository_id)?.path ??
    learned.repository_id
  const option = selectedOptionInfo(learned.options, learned.selected_option)
  const ai = parseAiOutput(learned.output)

  return (
    <div className="flex flex-col gap-4">
      <FactList>
        <Fact label="ID">
          <CopyableId value={learned.id} label="row id" />
        </Fact>
        <Fact label="Repository" wide>
          <CopyableId value={repositoryPath} label="repository path" wrap />
        </Fact>
        <Fact label="Level">
          <span className="capitalize">{learned.level}</span>
        </Fact>
        <Fact label="Family" text={learned.family}>
          <CopyableId value={learned.family} label="family" />
        </Fact>
        <Fact label="Key" wide>
          <CopyableId value={learned.key} label="key" wrap />
        </Fact>
        {learned.risk_tags.length > 0 ? (
          <Fact label="Risk tags" wide>
            <RiskTags tags={learned.risk_tags} />
          </Fact>
        ) : null}
        <Fact label="Scope">
          <Select
            value={learned.scope}
            onValueChange={(scope) => {
              update.mutate(
                { id: learned.id, body: { scope: scope as "repository" | "all" } },
                {
                  onError: (error) =>
                    toast.error("Could not update scope", { description: describeError(error) }),
                },
              )
            }}
            disabled={update.isPending}
          >
            <SelectTrigger aria-label="Scope" size="sm">
              <SelectValue>
                {learned.scope === "all" ? "All repositories" : "This repository"}
              </SelectValue>
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="repository">This repository</SelectItem>
              <SelectItem value="all">All repositories</SelectItem>
            </SelectContent>
          </Select>
        </Fact>
        <Fact label="Target">{permissionModeLabel(learned.target)}</Fact>
        <Fact label="Selected option" text={option.label}>
          {option.outcome ? (
            <StatusBadge size="sm" label={option.label} tone={OUTCOME_TONE[option.outcome]} />
          ) : (
            option.label
          )}
        </Fact>
        <Fact label="Learned">
          <When at={learned.created_at} label="learned" />
        </Fact>
        <Fact label="Updated">
          <When at={learned.updated_at} label="updated" />
        </Fact>
      </FactList>

      {ai ? (
        <FactList>
          {ai.label ? (
            <Fact label="AI label">
              <StatusBadge
                size="sm"
                label={AI_LABEL_TEXT[ai.label]}
                tone={AI_LABEL_TONE[ai.label]}
              />
            </Fact>
          ) : null}
          {ai.danger !== null ? (
            <Fact label="Danger">
              <span className="tabular-nums">{ai.danger.toFixed(4)}</span>
            </Fact>
          ) : null}
          {ai.allowProbability !== null ? (
            <Fact label="Allow probability">
              <span className="tabular-nums">{ai.allowProbability.toFixed(2)}</span>
            </Fact>
          ) : null}
          {ai.denyProbability !== null ? (
            <Fact label="Deny probability">
              <span className="tabular-nums">{ai.denyProbability.toFixed(2)}</span>
            </Fact>
          ) : null}
          {ai.allowThreshold !== null ? (
            <Fact label="Allow threshold">
              <span className="tabular-nums">{ai.allowThreshold.toFixed(4)}</span>
            </Fact>
          ) : null}
          {ai.denyThreshold !== null ? (
            <Fact label="Deny threshold">
              <span className="tabular-nums">{ai.denyThreshold.toFixed(4)}</span>
            </Fact>
          ) : null}
          {ai.cap ? (
            <Fact label="Cap" text={ai.cap}>
              {ai.cap}
            </Fact>
          ) : null}
          {ai.riskTags && ai.riskTags.length > 0 ? (
            <Fact label="Risk tags" wide>
              <RiskTags tags={ai.riskTags} />
            </Fact>
          ) : null}
        </FactList>
      ) : (
        <p className="text-sm text-muted-foreground">no model output</p>
      )}

      <div className="flex flex-col gap-3">
        <JsonBlock label="Tool call" value={learned.tool_call} />
        <JsonBlock label="Options" value={learned.options} />
      </div>
    </div>
  )
}

function RiskTags({ tags }: { tags: string[] }) {
  return (
    <span className="flex flex-wrap gap-1">
      {tags.map((tag) => (
        <Badge key={tag} variant="outline">
          {tag}
        </Badge>
      ))}
    </span>
  )
}

function JsonBlock({
  label,
  value,
  emptyText = "—",
}: {
  label: string
  value: unknown
  emptyText?: string
}) {
  return (
    <div className="space-y-1">
      <p className="text-xs text-muted-foreground">{label}</p>
      <pre className="max-h-64 overflow-auto rounded-md bg-muted p-2 font-mono text-xs">
        {value === null || value === undefined ? emptyText : stringify(value)}
      </pre>
    </div>
  )
}

function stringify(value: unknown): string {
  try {
    return JSON.stringify(value, null, 2) ?? String(value)
  } catch {
    return String(value)
  }
}
