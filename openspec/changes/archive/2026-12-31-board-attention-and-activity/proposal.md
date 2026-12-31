## Why

The goals board and goal panel read every session to show a few badges and each task's latest activity. Task pages and the session attention filter can supply those values with much less data.

## What Changes

- Include the latest session activity in task list rows.
- Read only sessions with an attention reason for board and goal-panel badges.
- Apply session events directly to the cached task activity and attention lists.
- Map attention items to their work even when the session has no attention reason.

## Capabilities

### Modified Capabilities

- `http-api-event-stream-and-usage`: Add the activity field to task rows.
- `needs-attention`: Identify the work behind a session subject.
- `desktop-app`: Use task rows and filtered session reads for board and goal-panel activity and badges.

## Impact

The daemon task list, attention data, and desktop board and goal panel change. Task detail, session rows, session listing behavior, the Sessions screen, and the command palette are outside this change.
