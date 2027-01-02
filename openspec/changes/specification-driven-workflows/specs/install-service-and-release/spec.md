# Spec Delta

## ADDED Requirements

### Requirement: No Node from the installer
The installer SHALL install no Node, and SHALL NOT fail on a host that has none.
Only the pinned OpenSpec needs it (`specification-tools`, "Pinned OpenSpec"),
and `ariadne doctor` reports a host without it (`specification-tools`, "Node
check of doctor").

#### Scenario: A host with no Node
- **WHEN** the installer runs on a host with no `node`
- **THEN** it ends as on a host with one, and it installs no `node`
