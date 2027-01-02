import { useQuery } from "@tanstack/react-query"

import type { Host, TaskDto, WorkflowStepDto } from "@/api"
import { CopyableId } from "@/components/copyable-id"
import { Fact, FactList } from "@/components/fact-list"
import { BranchValue, CommitValue } from "@/components/git-value"
import { IssueLink } from "@/components/issue-link"
import { PrLink } from "@/components/pr-link"
import { stepUsageRows, TokenFigure } from "@/components/token-figure"
import { Skeleton } from "@/components/ui/skeleton"
import { repositoriesQueryOptions } from "@/features/repositories/queries"
import { LANDING_MARKS } from "@/features/repositories/repository-options"
import { folderName } from "@/lib/format"
import { stepTitle } from "./steps"

export function TaskFacts({
  host,
  task,
  steps = [],
}: {
  /** The host that lists the task, which has its repository. */
  host: Host
  task: TaskDto
  steps?: WorkflowStepDto[]
}) {
  const repositories = useQuery(repositoriesQueryOptions(host))
  const repository = repositories.data?.find((one) => one.id === task.repo_id)
  const withSubtasks = task.subtasks.some((count) => count.all > 0) ? task.tree_usage : undefined
  return (
    <FactList>
      <Fact label="Branch" wide>
        <BranchValue branch={task.branch} />
      </Fact>
      {/* A review or babysit task works on a request, which has its own base. An
          older host sends none. */}
      {task.base_branch && !task.operation ? (
        <Fact label="Base" wide>
          <BranchValue branch={task.base_branch} label="base branch" />
        </Fact>
      ) : null}
      {task.landing && !task.operation ? (
        <Fact label="Landing">{LANDING_MARKS[task.landing].label}</Fact>
      ) : null}
      {task.worktree_path ? (
        <Fact label="Worktree" wide>
          <CopyableId value={task.worktree_path} label="worktree path" wrap />
        </Fact>
      ) : null}
      {repository ? (
        <Fact label="Repository" text={folderName(repository.path)}>
          <CopyableId value={repository.path} display={folderName} label="repository path" />
        </Fact>
      ) : task.repo_id && repositories.isPending ? (
        <Fact label="Repository">
          <Skeleton aria-label="Loading repository" className="h-4 w-20" />
        </Fact>
      ) : null}
      <Fact label="Tokens">
        <TokenFigure
          usage={task.usage.total}
          rows={stepUsageRows(task.usage, (step) => stepTitle(steps, step))}
        />
        {withSubtasks ? (
          <span className="flex flex-wrap items-center gap-x-1.5">
            <TokenFigure usage={withSubtasks} />
            <span className="text-muted-foreground">with subtasks</span>
          </span>
        ) : null}
      </Fact>
      {task.issue_url ? (
        <Fact label="Issue">
          <IssueLink url={task.issue_url} />
        </Fact>
      ) : null}
      {task.merge_commit ? (
        <Fact label="Merge commit">
          <CommitValue sha={task.merge_commit} label="merge commit" />
        </Fact>
      ) : null}
      {task.pr_url ? (
        <Fact label="Pull request">
          <PrLink url={task.pr_url} context={task.title} />
        </Fact>
      ) : null}
    </FactList>
  )
}
