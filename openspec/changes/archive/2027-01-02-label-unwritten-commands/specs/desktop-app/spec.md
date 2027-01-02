## ADDED Requirements

### Requirement: Row of a command that the agent still writes
While the agent still writes the command of a running call (`trajectory`,
"Command that the agent still writes"), its step row SHALL read
`Writing the command…` with the state icon of a pending step.

#### Scenario: A command that arrives
- **GIVEN** a running call with the title `Terminal`, whose command the agent
  still writes
- **WHEN** its row shows
- **THEN** the row has the icon `pending` and the text `Writing the command…`
- **WHEN** the command `npm test` arrives
- **THEN** the row has the icon `running` and the text `npm test`
