## 1. Deletion in the daemon

- [x] 1.1 Delete an ended task with its sessions, refuse one that has not ended
  or that another task waits for, and publish `task_deleted`. Proof:
  `cargo nextest run -p ariadne-daemon -E 'test(/^task_delete::/)'`.
- [x] 1.2 Leave a failed task with no goal out of the `live` list. Proof:
  `task_delete::a_failed_task_with_no_goal_leaves_the_live_list_and_keeps_its_work`.
- [x] 1.3 Delete the copy of a far task on its worker first. Proof:
  `task_moves::deleting_a_failed_far_task_deletes_its_copy_on_the_worker` and
  `task_moves::a_failed_far_task_is_kept_while_its_host_is_away`.

## 2. Command line

- [x] 2.1 Add `ariadne task rm` with its completion and its manual text. Proof:
  `cargo nextest run -p ariadne-cli`, with the new test
  `task_rm_deletes_an_ended_task_and_refuses_another`.

## 3. Desktop app

- [x] 3.1 Hide failed tasks under Active. Proof: `goal-board.test.tsx`, "hides a
  failed task under Active, in a goal and with no goal, and shows it in the
  other views".
- [x] 3.2 Add Delete task to the task menu. Proof:
  `task-action-feedback.test.tsx`, "deletes a failed task and closes its panel"
  and "shows why the daemon refuses a deletion, and keeps the panel".
- [x] 3.3 Take a deleted task out of the cache on `task_deleted`. Proof:
  `dispatch.test.ts`, "leaves the cache, and the lists that held it are read
  again".
