# Spec Delta

## MODIFIED Requirements

### Requirement: STE of the lines that the daemon builds
The word count and the banned list SHALL hold for each line that the daemon builds
and that reaches an agent: the news of the forge, the attention line of a goal, the
intro and omission notes of the handoff, the `Closes` line of an issue goal, the
text of a merge conflict, and a tool's refusal or a result string that it writes in
place of the daemon's JSON.

#### Scenario: Each built line
- **WHEN** each of these lines is checked
- **THEN** it obeys the two rules

### Requirement: Values that are fenced
These values SHALL be fenced:

```
an issue's title, body and URL (as those of the goal)
a request's title, body (in the explainer briefing, explanations), URL,
head and base branch names, head sha and reviewed sha
a comment's id, author, path and first line
a failed check's name, conclusion and URL, the rolled-up checks
the review decision and the state that a news line reports
a post's body
a step's return reason or completion summary
the files of a merge conflict
```

#### Scenario: A reviewer or keeper briefing
- **WHEN** a reviewer or keeper briefing or a news prompt renders
- **THEN** every forge value in it is fenced

#### Scenario: A merge conflict
- **WHEN** a briefing names a merge conflict (`workflows`, "Conflict in the briefing
  of a column")
- **THEN** the files in conflict are fenced
