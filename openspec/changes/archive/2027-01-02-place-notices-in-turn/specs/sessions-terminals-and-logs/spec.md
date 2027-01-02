## ADDED Requirements

### Requirement: Place of a notice in its turn
The terminal console and the desktop console SHALL show each warning note and
each compaction of a turn with segments where it came in the turn: under the
handle of its run while the run is closed, and between the steps of the run once
the run is open and its steps are read.

#### Scenario: A closed run
- **GIVEN** a turn with a run, a message and a second run, and a compaction that
  came in the first run
- **WHEN** the turn shows with its runs closed
- **THEN** the compaction is under the handle of the first run and above the
  message

#### Scenario: An open run
- **GIVEN** a run with a compaction between its two calls
- **WHEN** the reader opens the run
- **THEN** the compaction shows once, between the rows of the two calls

#### Scenario: Two notices in one closed run
- **GIVEN** a closed run with a compaction and then a warning
- **WHEN** the turn shows
- **THEN** both are under the handle of the run, the compaction first
