# Spec Delta

## ADDED Requirements

### Requirement: Batched read of a session page
The entries of a page of `GET /v1/sessions` SHALL be built from one batched read
of every session of the page: its title, its usage, the column of its agent and
the ID of the daemon. The number of queries is fixed, whatever the number of
sessions on the page.

#### Scenario: Many sessions and few sessions
- **WHEN** a page has fifteen sessions, and another has three
- **THEN** the daemon runs as many queries for both

#### Scenario: Entries of one batch
- **GIVEN** two sessions with a different usage, one of them of a column agent
- **WHEN** a client reads the page that has both
- **THEN** each entry carries the usage and the `step` of its own session

### Requirement: Rows behind a session page
Without `q`, `goal` and `task`, the number of rows that the daemon loads for a
page of `GET /v1/sessions` SHALL NOT grow with the number of sessions, tasks,
goals and pull requests that it holds.

#### Scenario: Sessions beyond the page
- **GIVEN** a page of two sessions
- **WHEN** the daemon gets twenty older sessions, with their goals and requests,
  and a client reads the page again
- **THEN** the page has the same two sessions and a larger `total`, and the
  daemon loads as many rows as before
