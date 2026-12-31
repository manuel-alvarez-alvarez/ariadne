## ADDED Requirements

### Requirement: OpenSpec change of a feat pull request
CI SHALL fail one check for a pull request whose title has the type `feat`, with
or without a scope or `!`, and which adds, renames, copies or edits no file under
`openspec/changes/`, the archive included. The failure SHALL name the fix.

#### Scenario: A feat with no change
- **WHEN** a `feat` pull request touches no file under `openspec/changes/`
- **THEN** the check fails and says to commit the change folder

#### Scenario: A feat that edits a change
- **WHEN** a `feat` pull request only edits `openspec/changes/<name>/tasks.md`
  in that folder
- **THEN** the check passes

#### Scenario: A feat that only deletes
- **WHEN** a `feat` pull request only deletes files under `openspec/changes/`
- **THEN** the check fails

#### Scenario: A feat with an archived change
- **WHEN** a `feat` pull request adds a file under `openspec/changes/archive/`
- **THEN** the check passes

#### Scenario: Another type
- **WHEN** a pull request has another type, such as `chore` or `fix`
- **THEN** the check passes

### Requirement: Runs of the feat change check
The check of a `feat` pull request SHALL run again after a push and after a title
edit.

#### Scenario: A title edit
- **WHEN** a title changes from `fix` to `feat`
- **THEN** the check runs again

### Requirement: Safety of the feat change check
The check of a `feat` pull request SHALL NOT run code of the pull request with a
token that can write.

#### Scenario: A pull request that edits the check
- **WHEN** a pull request changes the check script
- **THEN** the check runs the script of the base branch, with a read-only token
