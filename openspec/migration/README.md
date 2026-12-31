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
[`../config.yaml`](../config.yaml) has the writing rules in short. Use the full
vocabulary of OpenSpec. Simplified Technical English does not apply to a spec,
as the root [`AGENTS.md`](../../AGENTS.md#writing-openspec-text) says.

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

The table gives each part one place, so that each migrated spec has the same
form. OpenSpec needs `## Purpose` and `## Requirements`, and it accepts other
level-two sections too. A later change can add one.

One archive step reads the other sections. A change that removes the last
requirement of a capability retires it and deletes its `spec.md`. The archive
refuses that while the spec has text outside its title, its Purpose and its
requirements. Move that text first, or delete the spec by hand.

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
2. A behavior is one subject with one outcome. Use these cases to count:
   - Two subjects are two behaviors, also with the same outcome. "The daemon
     refuses a save and an approval" gives two requirements.
   - Two outcomes are two behaviors, also of one event. "A refusal shows the
     reason and keeps the draft" gives two requirements.
   - One subject and one outcome with a list of conditions is one behavior.
     "An approval gets 409 when A, when B and when C" gives one requirement, and
     each condition gets a scenario.
   - The fields of one answer, one record or one view are one behavior. A field
     with a rule of its own gives one more requirement.
   - A condition, an exception or a reason stays with the behavior that it
     qualifies.
3. Each statement of a rule goes in exactly one requirement. Do not leave a
   statement out, do not add one, and do not say one two times. Where two old
   rules state the same behavior, write one requirement in the place of the rule
   that states it in full, or of the first one. Give it the scenarios of both
   rules. The row of each rule in the map names it.
4. Put `SHALL` or `MUST` in the sentence that states the behavior. Keep the force
   of the old statement. A recommendation gets `SHOULD` and an option gets
   `MAY`. The strict check also needs a `SHALL` or a `MUST` in that requirement.
   Take the first case that applies:
   1. The old rule states what must happen with the recommendation or the option,
      such as the default of an absent field. Put that statement in the same
      requirement, with its `SHALL`.
   2. The old rule states no such thing. Do not invent an outcome. Add only the
      RFC 2119 meaning of the keyword, which adds no behavior:
      - A recommendation: "The daemon SHOULD wait for the relay. A different
        course MUST have a valid reason."
      - An option of a caller: "A client MAY send no host, and SHALL NOT be
        required to send one."
      - An option of the system: "The daemon MAY compress the answer, and SHALL
        NOT be required to do it."

   An option says only that a course is permitted. It does not say that each
   value is accepted. Keep each condition on a value that is sent, as the old
   rule states it, and add none. The scenario of case 2 takes the permitted
   course, and its `THEN` says only that this course is no error.
5. Keep the names that a user or another program sees: routes, fields, events,
   commands, flags, settings, file paths, statuses and button labels. Where a
   statement names an internal function, type, table or source file, say what
   that part does in its place.
6. Do not cut a statement and do not divide a behavior because its text has more
   than 500 characters. Take these steps in this order, until the text fits:
   1. Count the behaviors again by rule 2, and give each one its requirement.
   2. Move the examples and the edge cases into scenarios.
   3. Put the list, the table or the rest of the detail whole in a fenced code
      block of the requirement. Start with one sentence that has the `SHALL`,
      such as "Each event SHALL have the payload of its kind in this table:".
      The characters of a code block do not count, and an archive keeps it.
7. A list or a table that is one behavior stays whole in one requirement. A table
   whose rows are different behaviors, such as one route in each row, gives one
   requirement for each row.
8. Give each requirement a short title that names its behavior. The title is
   unique in the spec. Other text refers to it, so do not put a rule number in
   it.
9. Keep the order of the old rules, and in a rule keep the order of its
   statements. The main requirement of a rule is the one that holds the first
   normative statement of the rule. Other text refers to it when it means the
   whole rule.

## Scenarios

1. Each requirement has one scenario or more. Each scenario starts with
   `#### Scenario:` and the name of its case.
2. Its steps are `GIVEN` for the state, `WHEN` for the event, `THEN` for the
   outcome, and `AND` for one more of the step before it. A scenario needs a
   `THEN`, and a `GIVEN` or a `WHEN`. OpenSpec accepts a plain keyword and a bold
   one, such as `- WHEN` and `- **WHEN**`.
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
between them. The main title comes first, by rule 9 of
[Requirements](#requirements). Each requirement of the spec is in one row, or in
the row of each rule that states its behavior.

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
