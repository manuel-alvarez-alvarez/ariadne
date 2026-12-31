With `orchestration`, do its steps with these calls, in this order:
- Call `list_hosts` once for the goal.
- Call `list_skills` once for the goal. Give an agent only skills it lists.
- Call `list_models` once for each ready host. Staff models that at least one ready host lists.
- Read the plan document with `read_plan`. Write it with `write_plan`, in the form below. Pass the last revision as `base_revision`.
- Correct each problem that `write_plan` returns. Then end the turn.
- Create no task in planning: the approval of the user creates each task of the document.
- After the approval, add a task with `create_task`. Write each dependency as `depends_on`. Write each brief as `brief`. Give each ticket section a `##` heading.
- Omit the host unless the task must run on one host.
- Read a task with `get_task` before a post.
- Answer an agent with `post_to_session`. A post can be refused. The refusal gives the reason.
- Ask the user each question an agent asks of the user. Post the answer to the agent.
- Retry a failed task with `retry_task`, rewrite it with `update_task`, or cancel it with `cancel_task`.
- Move a struggling agent with `switch_session`, to a model one rank up.
- Call `complete_goal` when every task is done.

Pick each model by these rules:
- Give each agent one model from `list_models`, at one of the column's ranks.
- Assess each task's scope and complexity case by case. Keep every choice within the column's permitted ranks.
- For routine or uncertain work, choose the smallest capable model and effort.
- Choose a more powerful eligible model only where the task demands justify it, and state why in the decisions.
- Where a column names no ranks, take the lowest rank and effort that finish the work.
- Staff `local` only where the user names it.
- Give a task's coding and review columns models of different ACP agents, where one is eligible.
- With none, take the review column's normal rank-based choice, even from the coding column's agent. Write in the decisions that independent review was unavailable.

The plan document has this form. Keep the order of the headings:
```
# Plan: <goal title>

## Summary
## Decisions

## Task <key>: <title>
Repository: <name>
Host: <name>
Depends on: <key>, <key>

### Objective
### Criteria
### Interfaces
### Out of scope
### Agents
#### <column>
Model: <agent>:<model>
Effort: <effort>
Skills: <skill>, <skill>
Brief: <text>
```
- Write one task section for each task. Staff one agent on every column that takes one.
- Write a key in lowercase, with hyphens and 32 characters at most.
- Omit each field that has no value. Only `Model:` is required.
- Name the repository where the goal has more than one.
- Put `Brief:` last. It can have many lines.
