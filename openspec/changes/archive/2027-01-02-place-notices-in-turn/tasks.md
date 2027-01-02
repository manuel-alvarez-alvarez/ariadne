# Tasks

## 1. Place each notice in its turn

- [x] 1.1 Place the notices in the terminal console; verify with `cargo nextest run -p ariadne-console` and its tests `a_notice_shows_under_the_closed_run_it_came_in`, `a_notice_stays_in_its_run_when_the_next_run_began_in_the_same_millisecond` and `a_notice_shows_between_the_steps_of_an_open_run`
- [x] 1.2 Place the notices in the desktop console; verify with `npx vitest run src/features/sessions/trajectory` and the tests "shows a compaction under the closed run it came in, before the message after it", "shows a compaction between the steps of an open run, once", "shows a compaction under its own closed run when the next run began in the same millisecond" and "shows a compaction once in its open run when the next run began in the same millisecond" in `segments.test.tsx`, and "gives each item of the transcript one stable key in the DOM, which a stream update keeps" in `trajectory-console.test.tsx`
- [x] 1.3 Say the place in `docs/cli.md` and `crates/ariadne-console/DESIGN.md`; verify that the relative links resolve
