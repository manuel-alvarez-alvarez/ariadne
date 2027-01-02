import { useQuery } from "@tanstack/react-query"
import { useMemo } from "react"

import type { LineProblem } from "@/components/document-editor"
import { skillsQueryOptions } from "@/features/skills/queries"
import { describeError } from "@/lib/format"

import { workflowsQueryOptions } from "./queries"
import { useWorkflowParse, type WorkflowParseResult } from "./use-workflow-parse"
import { workflowAutocomplete, workflowHover } from "./workflow-help-extensions"

type WorkflowEditing = {
  parsed: WorkflowParseResult
  problems: LineProblem[]
  extensions: ReturnType<typeof workflowAutocomplete>[]
}

/** What a workflow document editor needs: the parse, its error mark and the help. */
export function useWorkflowEditing(document: string): WorkflowEditing {
  const parsed = useWorkflowParse(document)
  const { error, errorLine } = parsed
  const problems = useMemo(
    () => (errorLine ? [{ line: errorLine, message: describeError(error) }] : []),
    [error, errorLine],
  )
  const skills = useQuery(skillsQueryOptions()).data
  const workflows = useQuery(workflowsQueryOptions("local")).data
  const extensions = useMemo(() => {
    const catalogs = { skills: skills ?? [], workflows: workflows ?? [] }
    return [workflowAutocomplete(catalogs), workflowHover(catalogs)]
  }, [skills, workflows])
  return { parsed, problems, extensions }
}
