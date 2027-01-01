## ADDED Requirements

### Requirement: Read of the sessions in the command palette
The open command palette SHALL read no more than one page of `GET /v1/sessions`
from each reachable host for one text: with no text, the 50 sessions with the
newest activity, ended sessions included.

#### Scenario: A palette with no text
- **GIVEN** two hosts with more than 50 sessions each
- **WHEN** the reader opens the palette
- **THEN** the app reads one page of 50 sessions from each host, and no next page

### Requirement: Session search of the command palette
With text, the command palette SHALL send the text as `q` to each reachable
host, and list the sessions of the answers.

#### Scenario: A title past the newest page
- **GIVEN** a session titled "Zebra migration" that is not on the newest page
- **WHEN** the reader types `zebra` in the palette
- **THEN** the app sends `q=zebra` to each host, and the palette lists the session

### Requirement: Pause before a session search
The command palette SHALL wait for a pause in the typing before it sends a
search of the sessions.

#### Scenario: Five letters with no pause
- **WHEN** the reader types `zebra` with no pause
- **THEN** each host gets one search, with the text `zebra`

### Requirement: Fields of a session in a palette search
The command palette SHALL match the sessions of the newest page by their title,
seat or column, id, status, model and host name, also by fuzzy text and by words
in any order. A session past that page SHALL match only where its title contains
the typed text.

#### Scenario: A seat of a newest session
- **GIVEN** a reviewer session on the newest page of a host
- **WHEN** the reader types `reviewer`
- **THEN** the palette shows the session

#### Scenario: A seat of an older session
- **GIVEN** a reviewer session that is not on the newest page of its host
- **WHEN** the reader types `reviewer`, which its title does not contain
- **THEN** the palette does not show the session

#### Scenario: A session in both reads
- **GIVEN** a session on the newest page whose title contains `zebra`
- **WHEN** the reader types `zebra`
- **THEN** the palette shows the session one time

### Requirement: Closed palette and the sessions
A closed command palette SHALL NOT read a session.

#### Scenario: A closed palette over an open task
- **GIVEN** an open task panel and a closed palette
- **WHEN** the app shows the screen
- **THEN** the palette reads no session

## MODIFIED Requirements

### Requirement: Hosts of a palette search
The command palette SHALL search the goals, tasks and sessions of every
reachable host for each host pick. It reads the pages of the task lists and the
sessions as different requirements state (see "Every task page for a palette
search" and "Read of the sessions in the command palette").

#### Scenario: A task outside the pick
- **GIVEN** the pick `box`, and the tasks "Zebra on local" and "Zebra on box"
- **WHEN** the reader types `zebra`
- **THEN** the palette shows both tasks

### Requirement: Progress of a palette search
The command palette SHALL say "Searching…" until it has every task page of a
typed search and the session answer of each host.

#### Scenario: Pages still to read
- **GIVEN** a host with a page that did not arrive
- **WHEN** the reader types a search that no loaded row matches
- **THEN** the palette says "Searching…"

#### Scenario: A session search on its way
- **WHEN** the reader types a search that no loaded row matches, and a host did
  not answer it
- **THEN** the palette says "Searching…"
