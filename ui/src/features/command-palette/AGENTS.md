# ui/src/features/command-palette/AGENTS.md

- **Needs attention** leads the palette. Its rows are the attention list's own
  (`features/goals/attention.ts`), and a pick goes where `attentionTarget` says.
- Search the goal, task and skill lists under the keys that their own screens
  read, and fetch them only while the palette is open. Every page of the task
  lists is read once a search is typed.
- Never read every session. `palette-sessions.ts` reads one page of the newest
  from each host and, after a pause in the typing, one page that the daemon
  matches by title (`desktop-app`, "Session search of the command palette").
- Skills, workflows and repositories are `local`'s.
- Navigate through `src/routes/paths.ts`.
- Put an id in an entry's `keywords`, which match literally. In the scored text,
  the random letters of a ulid answer to almost any query.
- cmdk sorts the rows inside a group and not the groups. The palette orders the
  groups itself, by their best match (`score.ts`).
