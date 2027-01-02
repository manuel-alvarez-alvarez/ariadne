## MODIFIED Requirements

### Requirement: Key of each transcript item
Each block that the cursor of "Cursor keys of the transcript" in
`sessions-terminals-and-logs` selects SHALL have one key in the DOM, its
`data-item`:

```
brief:<turn>
prompt:<turn>
message:<step>
question:<step>
permission:<step>
run:<run>
step:<step>
group:<first step>
notice:<step>
plan:<plan>
```

#### Scenario: The keys of one turn
- **GIVEN** a turn with a seat brief, a prompt, a run, a message, an open
  question and a warning that came in the run
- **WHEN** the console draws the turn
- **THEN** the `data-item` keys start with `brief:`, `prompt:`, `run:`,
  `notice:`, `message:` and `question:`, in this order
- **AND** no two items have one key
