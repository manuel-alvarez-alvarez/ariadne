# ui/src/routes/AGENTS.md

Rules for routes, links and the floating pane. What the pane does is in
`desktop-app`.

## Routes

- Add a screen in `router.tsx`. There is no per-feature route file. The title of
  the header is the route's `handle.title`.
- Keep the **hash router**: a packaged build is served off Tauri's asset protocol
  with no history fallback, so a reload of a deep link resolves client-side.
- Keep the redirects of old links: `#/models` onto `#/agents`, and `#/tasks`,
  `#/goals/:goalId` and `#/tasks/:taskId` onto the board.

## Panels in the URL

Goals, tasks, sessions and pull requests have no pages. Search params open them
in one floating pane, which `src/components/detail-panels.tsx` reads:

| Param | What it opens |
| --- | --- |
| `?goal=` | a goal, on the board |
| `?task=`, `?pr=` | a task or a pull request, over any screen |
| `?session=` | a session's own panel |
| `?tab=sessions&session=` | a session inside the panel of a goal or a task |
| `?skill=`, `?workflow=` | the selected row of its own screen |
| `?host=` | the host of the entity; without it, `local` (`hostOf`) |
| `?focus=` | the control that takes the keyboard when the panel opens |

- Link with the helpers of `paths.ts` (`paths.goal`, `taskPanelFrom`,
  `sessionPanelFrom`, `usePanelSessionTo`, …), never with a path written by hand.
  They keep the screen and the filters behind the panel. Each takes the host
  last.
- Inside the task panel, read the host with `usePanelHost()`. The session view,
  the console and its actions take a `host` prop.
- Give a screen's own tab a param other than `?tab=`, which is a panel's. The
  Permissions screen uses `?section=`.

## The Sessions screen is the exception

There, `?goal=` and `?task=` filter the list and open no panel. See
`src/features/sessions/filters.ts`.

- So each helper that opens a panel takes the screen it opens **from**.
  `taskPanelFrom` lands on the board from there, and `sessionPanelFrom` keeps the
  filters. `attentionTarget` and the others build on these two.
- Name a goal or a task panel that is carried there with `?panel_goal=` or
  `?panel_task=`, which filter nothing. Close it as `carried`, which leaves the
  filters.

## The pane

`PanelSheet` owns the close decisions and the focus return, over
`ui/docked-pane.tsx`. It holds one panel at a time: another panel replaces it and
does not stack.

- A panel opens on its own first control, never on Pin, Expand or Close
  (`[data-pane-control]`). `PanelHeader` draws those three: add no row for them.
- Escape in the pane closes it outright, never back to a goal that a task
  replaced. A modal portal owns its own Escape.
- Use `ui/sheet.tsx` only for modal drawers and the details of a learned
  permission and an AI gateway model.

## The pin

Pinning reserves the pane's width through `InspectorLayoutContext`, and does not
move or remount its content. `src/components/pinned-navigation.test.tsx`,
`paths.test.ts` and `panel-history.test.ts` prove these rules:

- Keep the pin in the shell and store it with `useInspectorPin`. Clear it from
  the Unpin control only, never on a close.
- Move focus to the pane only when it leaves the split layout. A pane that opens
  narrow with the pin on keeps its opener.
- Build a link that keeps a pinned panel with `carriedPanelSearch`. The sidebar
  and the Forge tabs use it.
- Return each panel bare from `DetailPanels`, so a carried one stays mounted.
- Read the open panel with `shownPanel`, not with a param name of your own.
- Send a `?goal=` link from another screen to the board, also with the pin on.
  Keep it there only where a pinned goal pane is open, or the pane already holds
  that goal.
- Rewrite the entry on close where it was pushed over a pinned pane
  (`useCloseOutright`).
