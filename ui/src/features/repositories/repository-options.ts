/**
 * The two options of a repository, in the order the dialog lists their values:
 * how its work lands, and the tool that holds its specification.
 */

import { FileTextIcon, GitMergeIcon, GitPullRequestIcon } from "lucide-react"

import type { Landing, SpecificationTool } from "@/api"
import type { Mark } from "@/components/fact-pill"

/** An option is a setting, so none of its values is good or bad. */
const TONE = "bg-muted text-foreground/75"

export const LANDING_MARKS: Record<Landing, Mark> = {
  merge: { label: "Merge", icon: GitMergeIcon, tone: TONE },
  pr: { label: "Request", icon: GitPullRequestIcon, tone: TONE },
}

/** Each tool the daemon knows: the type fails where one has no mark here. */
export const SPECIFICATION_MARKS: Record<SpecificationTool, Mark> = {
  openspec: { label: "OpenSpec", icon: FileTextIcon, tone: TONE },
}
