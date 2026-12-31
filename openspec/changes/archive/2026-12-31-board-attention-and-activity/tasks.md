## 1. Daemon responses

- [x] 1.1 Return the latest stored session activity in each task row. Run `each_task_row_reports_its_newest_activity_even_from_an_ended_session` and the `task_list` integration module.
- [x] 1.2 Include work IDs for attention session subjects. Run `an_open_question_is_one_attention_item_until_it_closes`.

## 2. Desktop board and goal panel

- [x] 2.1 Read activity from task rows, patch it from session events, and filter each session page. Run `goal-board.test.tsx`, `goal-board-group.test.tsx`, `task-card.test.tsx`, and the event race in `dispatch.test.ts`.
- [x] 2.2 Verify badge and block updates from the filtered list and the attention response. Run `goal-board.test.tsx` and `goal-panel.test.tsx`.
