# ui/src/features/sessions/AGENTS.md

Rules for the session console and the sessions tables. What they do is in
`desktop-app`, `trajectory` and `sessions-terminals-and-logs`. What each module
does is in the comment at its head.

## The console

The app draws the console in React from the daemon's trajectory, in the layout
and the blocks of the terminal console. The pane is
`trajectory/trajectory-console.tsx`, its state is `trajectory/store.ts`, and the
parts it shares are in `console/`.

- The daemon folds the events. Write no fold of events here, and read a session
  through the trajectory routes alone. Read no page of steps to find a notice.
- Give each block that the cursor selects one stable `data-item` key
  (`prompt:`, `brief:`, `message:`, `question:`, `permission:`, `run:`, `step:`,
  `group:`, `notice:`, `plan:`).
- Compare no step ids as text: `<id>:output:<n>` does not sort by time. Keep the
  daemon's order with `mergeInOrder` and `runSteps` (`trajectory/run-order.ts`).
- Keep what must survive an unmount in `console/console-view-state.ts`, and write
  it with `updateViewState`. Expand, collapse and a change of tab each mount a
  new pane.
- Put a new action of the composer in the plus menu or the send menu. The row
  has those two buttons and no more.
- The shared parts of `console/` keep their own look. Where one draws a fixed
  colour, recolour it on a wrapper, as `[&_.text-purple-500]:text-question-fg`
  does for the question form.
- An attention block draws the same `FormCard` as the console, and reads the
  questions under the `{ stamp }` key.

## Answers

A wrong answer can allow a call. **Change the answer path only with a test for
each guard** of "First answer key of a hidden permission"
(`sessions-terminals-and-logs`), for a click and for a key.

- While a permission waits, the daemon takes any input as its answer, so the
  console sends no text then.
- No button of the transcript region shows over an option of an open request
  (`REQUEST_OPTIONS`). `Jump to latest` hides there too.
- The waiting row shows in status row 1. It covers no transcript row and moves
  none.
- A drag is no click (`trajectory/drag-guard.ts`).

## Scroll

`trajectory/transcript-scroll.ts` is the only code that writes the offset of a
transcript box, and the only owner of the follow state (`desktop-app`, "One
writer of the transcript scroll offset"). Call its operations (`follow`, `hold`,
`reveal`, `page`, `noteOutput`), never the box's `scrollTop`.

- Only the reader's input stops or starts the follow. A move with no input of
  the reader changes no follow state.
- `New output` comes from the updates of the stream, never from measured pixels.
- WKWebView has no CSS scroll anchoring, so do not rely on `overflow-anchor`.
- A native touch scroll cancels its pointer, so follow the touch events.
- Add no scroll library and no virtual list library.

## Keys

- The pane claims the console's keys on its own element, so the shell's chords
  never hear them. Escape in the console never reaches the pane or the modal.
- Change a key in `trajectory/console-keys.ts` and in `ui/README.md`, in the same
  order. `console-keys-docs.test.ts` fails when they differ.

## Tests

- Build turns and steps with `src/test/trajectory.ts`, and drive the console
  through the `EventSource` stand-in of `src/test/event-source.ts`.
- The steps route answers `?subagent=<id>` with the main turn's header around the
  steps of the lane. Write a lane fixture in that envelope, with the main lane in
  its header.
- `drawnColours` (`src/test/colours.ts`) finds a fixed colour that is not
  recoloured.
- Prove layout, scroll, tabs, keys and answer guards in the `*.browser.test.tsx`
  files of `trajectory/`. Move the view with real input from
  `src/test/browser-console.tsx` (`turnWheel`, `pointer`, `clickAt`, `clickOn`,
  `dragScrollBar`, `dragOver`, and `touchDrag` in Chromium alone). A bare write
  of `scrollTop` in a test is the box's own move.
- `mountDocked` mounts the console in the real height chain of the panel.
- A green browser test is not proof of the Tauri window (`desktop-app`, "Primary
  surface of the app"). Check a scroll change there too.

## Sessions tables

- The Sessions screen gives its rows as `blocks`, and `WindowBody`
  (`src/components/window-body.tsx`) mounts only the rows near the window and the
  row that last had the focus. Give each column a width, and draw one `<tr>` for
  each row. jsdom mounts every row, so prove the window in a browser test.
- Both tables use `SessionRowMenu`. The table holds its `SessionRowDialogs`, so a
  dialog stays open when its row leaves the list. The items of the menu hold its
  reads, so a closed menu has none.
- The rules for the cached lists are in
  [`src/api/AGENTS.md`](../../api/AGENTS.md#lists-of-sessions) and
  [`src/events/AGENTS.md`](../../events/AGENTS.md#patching-the-sessions-lists).
