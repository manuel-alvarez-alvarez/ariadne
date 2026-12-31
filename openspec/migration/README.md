# Migration of the specs to OpenSpec

This directory holds the rules and the maps for the move of each spec under
`specs/` to `openspec/specs/`. It is not a part of the OpenSpec tree, and the
CLI does not read it.

- [`names.md`](names.md) maps each current spec file to its capability name.
- `rules/<capability>.md` maps each old rule number to its requirements.
- [`../specs/plan-documents/spec.md`](../specs/plan-documents/spec.md) and
  [`rules/plan-documents.md`](rules/plan-documents.md) are the first migrated
  spec. Use them as the example.

The syntax of a spec is the syntax of OpenSpec, with nothing added. Its docs
define it: [concepts](https://github.com/Fission-AI/OpenSpec/blob/main/docs/concepts.md)
and [writing specs](https://github.com/Fission-AI/OpenSpec/blob/main/docs/writing-specs.md).
[`../config.yaml`](../config.yaml) has the writing rules in short.

## Steps for one spec

1. Find the capability name in [`names.md`](names.md).
2. Write `openspec/specs/<capability>/spec.md` by the rules below.
3. Write `openspec/migration/rules/<capability>.md`.
4. Read each old rule again. Make sure that each of its statements is in
   exactly one requirement.
5. Run `scripts/openspec.sh validate --all --strict`.

Do not edit the old spec, its index row or a test. A migration changes the
form of a spec and not its content. Where the old spec disagrees with the code,
keep the statement and name the disagreement in the task report.

## Where each part of an old spec goes

| Part of the old spec | Place in the new spec |
| --- | --- |
| Frontmatter (`id`, `status`, `updated`, `areas`, `commits`, `tests`) | Nowhere. The old file has it. |
| `# <title>` | `# <title> Specification` |
| Text between the title and the first heading | The start of `## Purpose`. A normative statement in it that no rule states is a requirement instead, before the others. |
| **Scope**, in | `## Purpose`, as a list below the line `In scope:` |
| **Scope**, out | `## Purpose`, as a list below the line `Out of scope:` |
| **Known gap** | `## Purpose`, as a list below the line `Known gaps:`, after the scope |
| A section that defines terms | `## Purpose`, as a list below the line `Terms:`, before the scope |
| A numbered rule | One requirement for each behavior of the rule |
| A normative statement outside the numbered rules, in each section and also in Scope or Known gap | A requirement, in the place of its section |
| A table, a list or a code block of a rule | The text of the requirement that it specifies |
| A code block or a table that shows a whole section | The first requirement of that section |
| A heading that groups rules | Nowhere. The requirements keep the order of the rules. |
| A reason, or an example that is not a separate behavior | The text of its requirement, or a scenario |
| **Acceptance criteria** | The scenarios of the rules that each criterion names |
| **Sources** | Nowhere. The old file has it. |
| Text about the history of the spec, such as the rules that it replaced | Nowhere |

`## Purpose` and `## Requirements` are the only two level-two headings. OpenSpec
accepts another section, but its format does not define one, and an archive that
retires a capability refuses a spec that has one.

## What `--strict` refuses

These limits come from CLI version 2.5.0, by a test of each one.

| Input | Result |
| --- | --- |
| A requirement text of more than 500 characters | Refused |
| A requirement text with no `SHALL` and no `MUST`, also when it has `SHOULD` or `MAY` | Refused |
| A requirement with no scenario | Refused |
| A scenario with no `THEN`, or with no `GIVEN` and no `WHEN` | Refused |
| Two requirements with one title in a spec | Refused |
| A `###` heading under `## Requirements` that is not a requirement, such as a group heading | Refused |
| A `## Purpose` of fewer than 50 characters | Refused |
| Numbered sentences, a list or a table in a requirement text | Accepted, and each character counts |
| A fenced code block in a requirement text | Accepted, and its characters do not count |
| A level-two section with another name | Accepted |

The requirement text is the text between the requirement heading and its first
scenario. An archive keeps all the text of the requirements that a change does
not name. It also keeps the Purpose, the tables, the code blocks and the order.
It replaces the whole block of a modified requirement.

## Requirements

1. A rule with one behavior gives one requirement. A rule with more than one
   behavior gives one requirement for each behavior.
2. A behavior is one outcome that a tester can see fail while the rest of the
   rule holds. A list of conditions with the same outcome is one behavior, and
   each condition gets a scenario. A condition, an exception or a reason stays
   with the behavior that it qualifies.
3. Each statement of a rule goes in exactly one requirement. Do not leave a
   statement out, do not add one, and do not say one two times.
4. Put `SHALL` or `MUST` in the sentence that states the behavior. A statement
   that the old spec gives as a recommendation gets `SHOULD`, and one that it
   gives as an option gets `MAY`. The strict check also needs a `SHALL` or a
   `MUST` in that requirement, so state the part that always holds with it.
   For example: "The daemon SHALL accept a section with no text."
5. Keep the names that a user or another program sees: routes, fields, events,
   commands, flags, settings, file paths, statuses and button labels. Where a
   statement names an internal function, type, table or source file, say what
   that part does in its place.
6. Where the text has more than 500 characters, split it into more behaviors,
   or move examples and edge cases into scenarios. Do not cut a statement.
7. Where one long list or table is one behavior and does not fit, give each
   group of its rows a requirement.
8. Give each requirement a short title that names its behavior. The title is
   unique in the spec. Other text refers to it, so do not put a rule number in
   it.
9. Keep the order of the old rules. The first requirement of a rule is its main
   one, which other text refers to when it means the whole rule.

## Scenarios

1. Each requirement has one scenario or more. Each scenario starts with
   `#### Scenario:` and the name of its case.
2. Its steps are list items: `- **GIVEN**` for the state, `- **WHEN**` for the
   event, `- **THEN**` for the outcome, and `- **AND**` for one more of the
   step before it. `GIVEN` is optional.
3. An acceptance criterion gives the outcome of a scenario. Put the scenario
   under the requirement that states that outcome. A criterion that names more
   than one rule gives a scenario to each one that it proves.
4. A scenario holds no test name and no path of a test file. Read the test of a
   criterion when you need the exact input and outcome.
5. Where a criterion says more than its rules, put that outcome in a scenario of
   the nearest requirement. Where no requirement is near, write one.
6. Where no criterion covers a requirement, write its scenario from the rule. Do
   not put an outcome in it that the old spec and the code do not have.

## References

A reference to a rule of the same spec becomes the title of its requirement:
`(see "Stale base revision")`. Where the rule gave more than one requirement,
use the title of the one that the text means.

A reference to a different spec becomes a mark, because the titles of that spec
can be absent still:

| Old reference | Mark |
| --- | --- |
| `(037)`, the whole spec | `[[hosts]]` |
| `(037, rule 138)` | `[[hosts#138]]` |
| `(037, rules 102 to 105)` | `[[hosts#102]], [[hosts#103]], [[hosts#104]], [[hosts#105]]` |

- The part before `#` is a capability name from [`names.md`](names.md).
- The part after `#` is the key of a row in `rules/<capability>.md`, as
  [Rule maps](#rule-maps) defines it. One mark names one rule.
- Write the mark also for a spec that has its migration already. A later task
  replaces every mark by a title.
- The marks count in the 500 characters.

A superseded spec has no capability. Refer to the spec that replaced it: 004 and
005 to `[[workflows]]`, 018 to `[[posts-to-a-session]]`, and 023 to
`[[metrics]]`. Where the text names one rule of a superseded spec, name the rule
of the new spec that holds that behavior now. Where none holds it, name the
whole new spec.

## Rule maps

`rules/<capability>.md` has a table with one row for each old rule and two
columns: the key of the rule, and the titles of its requirements with `<br>`
between them. The main title comes first. Each requirement of the spec is in
exactly one row.

The key is the number of the old rule as the old spec writes it, such as `12` or
`7a`. Some specs need more than the number:

| Case | Key | Example |
| --- | --- | --- |
| A number that two sections use | The section heading, a colon and the number | `Titles: 2` |
| A number that one section uses two times | The number and its place in the section | `7 (first)`, `7 (second)` |
| Statements with no number | The nearest heading above them | `Webhook events` |
| Statements with no number and no heading but the title | `Introduction` | `Introduction` |

For a number that two sections use, each of its rows has the section heading.
Use the same key in a mark: `[[http-api-event-stream-and-usage#Titles: 2]]`.
