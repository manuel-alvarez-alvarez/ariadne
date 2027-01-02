import type { TaskDto, WorkflowStepDto } from "@/api"
import { CopyableId } from "@/components/copyable-id"
import { Fact, FactList } from "@/components/fact-list"
import { BranchValue, CommitValue } from "@/components/git-value"
import { IssueLink } from "@/components/issue-link"
import { PrLink } from "@/components/pr-link"
import { stepUsageRows, TokenFigure } from "@/components/token-figure"
import { LANDING_MARKS } from "@/features/repositories/repository-options"
import { stepTitle } from "./steps"

export function TaskFacts({ task, steps = [] }: { task: TaskDto; steps?: WorkflowStepDto[] }) {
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
      <Fact label="Tokens">
        <TokenFigure
          usage={task.usage.total}
          rows={stepUsageRows(task.usage, (step) => stepTitle(steps, step))}
        />
      </Fact>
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
      {task.issue_url ? (
        <Fact label="Issue">
          <IssueLink url={task.issue_url} />
        </Fact>
      ) : null}
    </FactList>
  )
}
