# ui/src/components/AGENTS.md

Rules for the shared parts. Build each header, facts block and table from them
(`desktop-app`, "One layout and action model for each header" and "One design of
the facts blocks").

## Parts

| Part | Use |
| --- | --- |
| `HeaderActions` (`header-actions.tsx`) | The actions of a panel, a section, a card or a screen header. In a panel of the pane, mark no action `primary`: each one goes in the menu. In another header, mark at most two. Mark each destructive one `destructive`: it goes in the menu. Pass `controlRef` to the `finalFocus` of the dialog an action opens. Use `size="icon"` in the screen header alone. |
| `PanelHeader` (`panel-header.tsx`) | The header of a panel in the pane: the breadcrumb with the ancestor alone, the title, the menu (`actions`) and the frame controls. Add no other icon to its title row. |
| `PaneTabsList` (`pane-tabs.tsx`) | The tabs of a panel. They stay in view while the body scrolls. |
| `OverlayHeader` (`ui/overlay-header.tsx`) | The header of each sheet and each dialog, with its Close. Put a control of the header in `actions`. `DialogContent` and `SheetContent` draw no Close. |
| `EditorActions` (`editor-actions.tsx`) | Save, Discard and the overflow menu of a document editor, in the screen header. |
| `HEADER_TITLE` (`title-style.ts`) | The style of a screen, pane, sheet or dialog title. The parts above set it. |
| `FactList`, `Fact` (`fact-list.tsx`) | The facts block of a panel or a sheet. Pass no class, size or column count. Leave out a fact with no value, and draw no dash; a zero is a value. Set `wide` on a path, a branch, a key or a list, and pass each free text as `text`. Draw an identifier and a path with `CopyableId`, a branch with `BranchValue` and a commit with `CommitValue` (`git-value.tsx`), a pull request with `PrLink`, a model with `ModelPin`, and give another link `FACT_LINK`. |
| `SectionTitle` (`section-title.tsx`) | Each `h2` to `h4` inside a screen, a pane or a dialog. A bare heading fails `section-title.test.ts`. |
| `CodeBlock` (`code-block.tsx`) | Code in the console and in Markdown. Change its colours in `src/lib/highlight-style.ts`, which the diff viewer shares. |

In a test, open an overflow menu with `headerMenuItem`
(`src/test/header-menu.ts`).

## The screen header

Every screen renders under one header bar (`app-shell.tsx`), and the route's
`handle.title` supplies its only `h1`.

- `PageHeader` takes the title tooltip, the `filters` and the fixed `actions`,
  which hold the primary buttons. Use `PageHeaderFilters` when a selected tab
  supplies the controls, `PageHeaderLead` for the tabs (with `HEADER_TABS`) or
  the count, and `PageHeaderActions` for the actions of a part of the screen.
- Do not add a body row that holds only tabs, a count or Save and Discard
  (`desktop-app`, "No row of tabs alone in a body").
- Give each control a stable ID. Set `active` for a filter whose value differs
  from its default.
- Put no label beside a control. Name what a select filters in its choices ("All
  ranks") and in its `aria-label`. Draw an on/off control with `HeaderToggle`,
  and a labelled action that folds to its icon with `HeaderButton`.
- The header folds the controls that do not fit into one Filters button
  (`desktop-app`, "Measure of the header space"). Below 72rem the fixed controls
  hide their labels with `@max-[72rem]/header:`: use the same width for a new
  one. The title must fit at each width from 36rem up.
- A screen without the shell renders its controls in place. Use
  `PageHeaderContext` in screen tests and real layout in browser tests.

## Tables

Use `DataTable` (`data-table.tsx`) for every table and `RowMenu`
(`row-menu.tsx`) for its row actions.

- Put all row actions inside the menu, name the row in its trigger, and use the
  trigger ref as the final focus of a dialog that the menu opens. Omit the
  heading of the last column, so it gets the screen-reader label **Actions**.
- Learned permissions, agent models and both sessions tables scroll sideways with
  `pinnedEnd`. The two Forge tables, Repositories, Hosts and the models of an AI
  gateway use `fold`. Draw a fact of a folding row with `FactPill`, and put
  `PillWord` (`features/forge/forge-table.tsx`) before a pill that no column
  heading names.
- An interactive detail row uses `OpenTableRow`, and its first menu item is
  **Open**.
- A model's Rank and Available cells show values. Its menu changes them.
- The rows of the sessions tables have rules of their own, in
  [`features/sessions/AGENTS.md`](../features/sessions/AGENTS.md#sessions-tables).

## Hosts

- Show a host with `HostLabel` or `HostDot` (`desktop-app`, "Icon and name of a
  host"). Use `HostName` or `HostOption` where the name must be visible too, and
  plain text in a tooltip, an accessible label or a toast.
- Use `HostSelect` for a select over hosts and `HostOption` for a list that is no
  select. Do not write a host row by hand (`desktop-app`, "One format of a host
  in a list").
- A row or a panel shows the icon only where `useRowsShowHost()` or
  `usePanelShowsHost()` (`hooks/use-host-label.ts`) says so (`desktop-app`, "Host
  on a row under All hosts"). `HostCoverage` shows the absent hosts.
- Take the colour from `hostColor` (`lib/host-color.ts`) and the `--host-<name>`
  tokens of `index.css`.
- Load each Lucide icon of a host on demand.

## shadcn/ui

The style is `base-nova`, on [Base UI](https://base-ui.com) and not Radix. Compose
with the `render` prop, not `asChild`. It has `field` (`Field`, `FieldLabel`,
`FieldError`, …) in place of the older `form` wrapper.

Add a component with `npx shadcn@latest add <name>`. Three snags:

- It may write to a literal `@/` directory. Move the files into `src/`.
- Its output can trip `noUnusedLocals` or a Biome rule. Fix the file, or add an
  override under `src/components/ui/**` in `biome.json`.
- `npm run check:unused` fails on a primitive that nothing renders. Use it or
  delete it.
