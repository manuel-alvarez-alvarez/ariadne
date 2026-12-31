## Decisions

- Look up activity for the task IDs on the returned page in one store query. Use the existing task ID index and the session listing's normalized activity key. This avoids a migration and compares timestamps across offsets and fractional precisions.
- Follow the filtered session pages to their end with the shared session reader. The board needs every flagged row to choose badges, so it uses the complete-list cache and its event patch, which also accepts relayed far sessions. The Sessions screen keeps its own paged view.
- Patch only task rows already in the cache from session events. Keep the latest stamp across task updates, and apply events that arrive during a page read to the answer too. A far task's activity still comes from relayed events on the source daemon and from stored sessions on the worker.
- Carry work IDs on existing session attention subjects. Planning and native questions can raise attention items without setting session flags. Their blocks still need a task or goal, and looking up these sessions would undermine the filtered read.
