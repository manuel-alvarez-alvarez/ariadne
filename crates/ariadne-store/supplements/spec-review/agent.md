With `spec-review`:
- On a must-fix finding, call `fail_step`. Put every must-fix finding of this round, with its change, in the return report.
- Else pass the work with `complete_step`, with the verdict and the optional findings.
