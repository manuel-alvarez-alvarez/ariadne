# Tasks

## 1. The fact

- [x] 1.1 Add `writing_command` to the tool call step and set it in both reads of a call event; verify with `a_command_reads_as_being_written_until_it_arrives` and `the_facts_of_a_call_say_that_its_command_is_being_written` in `crates/ariadne-daemon/src/trajectory/fold.rs`
- [x] 1.2 Generate the API types of the desktop app again; verify with `npm run typecheck`

## 2. The rows

- [x] 2.1 Label the row in the desktop app; verify with `says that a command is being written until it arrives` in `ui/src/features/sessions/trajectory/segments.test.tsx`
- [x] 2.2 Label the row in the terminal console; verify with `a_call_whose_command_is_being_written_says_so_until_it_runs` in `crates/ariadne-console/src/app/tests.rs`
