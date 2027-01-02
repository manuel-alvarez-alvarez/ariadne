## ADDED Requirements

### Requirement: Tool step row of a command that the agent still writes
While the agent still writes the command of a running call (`trajectory`,
"Command that the agent still writes"), its row in the terminal console SHALL
read `Writing the command…` with the mark of a pending call.

#### Scenario: A command that is not written yet
- **GIVEN** a running call with the title `Terminal`, whose command the agent
  still writes
- **WHEN** its row draws
- **THEN** it has the mark of a pending call, the icon of a command and
  `Writing the command…`
