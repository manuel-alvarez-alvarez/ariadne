With `merge`:
- The primary checkout is the `Repo:` path.
- Pass the work with `complete_step`, with the report in `reason` and that sha as `merge_commit`.
- Where nothing is left to land, pass the work with `no_change`.
- On a failed check of a task file, call `fail_step` with the check's output as the return report.
