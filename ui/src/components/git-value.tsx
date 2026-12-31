/** A branch and a commit id as a facts block shows them: the icon, the mono text and a copy button. */

import { GitBranchIcon, GitCommitHorizontalIcon } from "lucide-react"

import { CopyableId } from "@/components/copyable-id"
import { shortSha } from "@/lib/format"

const ROW = "inline-flex max-w-full min-w-0 items-center gap-1.5"
const ICON = "size-3.5 shrink-0 text-muted-foreground"

export function BranchValue({ branch, label = "branch" }: { branch: string; label?: string }) {
  return (
    <span className={ROW}>
      <GitBranchIcon aria-hidden className={ICON} />
      <CopyableId value={branch} label={label} truncate="middle" />
    </span>
  )
}

/** The short id shows, and the full one is copied. */
export function CommitValue({ sha, label = "commit" }: { sha: string; label?: string }) {
  return (
    <span className={ROW}>
      <GitCommitHorizontalIcon aria-hidden className={ICON} />
      <CopyableId value={sha} display={shortSha} label={label} />
    </span>
  )
}
