# Spec Delta

## MODIFIED Requirements

### Requirement: New fields of AcpAgentDto
`AcpAgentDto` SHALL get the fields of this table:

```
| Field | Content |
| --- | --- |
| `name` | the `name` of the entry, else the id |
| `description` | the `description` of the entry, or null |
| `kind` | the kind of the entry for this machine (see "Choice of a kind"), or null |
| `index_version` | the version of the index, or null |
| `install` | null, or `{version, kind, installed_at}` of the record |
| `upgrade_version` | the version of the index where it is newer than the installed one, else null |
| `pinned` | true when an unfinished task pins a model of the agent |
| `operation` | null, or the `AgentOperationDto` that runs or that failed last |
```

#### Scenario: An installed agent
- **WHEN** a client reads it
- **THEN** it has these fields
