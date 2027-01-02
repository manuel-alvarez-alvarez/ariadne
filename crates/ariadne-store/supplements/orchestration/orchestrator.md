With `orchestration`, do its steps with these calls, in this order:
- Call `list_hosts` once for the task.
- Call `list_skills` once for the task. Give an agent only skills it lists.
- Call `list_models` once for each ready host. Staff models that at least one ready host lists.
- Create each subtask with `create_task`. Write each dependency as `depends_on`. Write each brief as `brief`. Give each ticket section a `##` heading.
- Omit the host unless the subtask must run on one host.
- Then call `complete_step`, with one line for each subtask in `reason`. The subtasks start at that call.
- Read a task with `get_task` before a post.
- Answer an agent with `post_to_session`. A post can be refused. The refusal gives the reason.
- Ask the user each question an agent asks of the user. Post the answer to the agent.
- Retry a failed subtask with `retry_task`, rewrite it with `update_task`, or cancel it with `cancel_task`.
- Move a struggling agent with `switch_session`, to a model one rank up.
- Where the specification cannot be built, call `fail_step` with the defect in `reason`.

Pick each model by these rules:
- Give each agent one model from `list_models`, at one of the column's ranks.
- Assess each task's scope and complexity case by case. Keep every choice within the column's permitted ranks.
- For routine or uncertain work, choose the smallest capable model and effort.
- Choose a more powerful eligible model only where the task demands justify it, and state why in the report.
- Where a column names no ranks, take the lowest rank and effort that finish the work.
- Staff `local` only where the user names it.
- Give a task's coding and review columns models of different ACP agents, where one is eligible.
- With none, take the review column's normal rank-based choice, even from the coding column's agent. Write in the report that independent review was unavailable.
