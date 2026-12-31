# Migrate a spec to OpenSpec

This page states how a spec of [`specs/`](../../specs/README.md) becomes an
OpenSpec capability. It is all that you need to migrate one spec. The worked
example is [`plan-documents`](../specs/plan-documents/spec.md), from
[`specs/046-plan-documents.md`](../../specs/046-plan-documents.md).

A migration changes the form of a spec and not its behavior. Keep each rule,
each condition, each value and each exception.

## What you write

For one old spec, write these two files:

| File | Content |
| --- | --- |
| `openspec/specs/<capability>/spec.md` | The new spec. |
| `openspec/migration/rules/<capability>.md` | The map of each old rule to its requirement. |

Take the capability name from [`names.md`](names.md). Do not change the old
spec. While `specs/` exists, a later change of behavior goes to both copies.

Do not write `openspec/AGENTS.md`: `openspec update` deletes it.

## Steps

1. Read the old spec whole, and the example.
2. List each old rule with its key (see [The key of an old rule](#the-key-of-an-old-rule)).
3. Write the title, the Purpose, the scope and the known gaps.
4. Write one requirement for each rule, in the order of the old spec.
5. Put each acceptance criterion in the requirement that it proves, as a scenario.
6. Give a scenario to each requirement that has none.
7. Write the rule map.
8. Run each check in [Checks](#checks).
9. Read the old spec again, rule by rule, beside the new one. Correct each lost
   condition, value and exception.

## What the validator refuses

These facts are from tests of `validate --all --strict` with CLI version 2.5.0.

| Text in a spec | Result |
| --- | --- |
| A requirement text of more than 500 characters | Refused |
| A requirement text with `SHALL` or `MUST` | Accepted |
| A requirement text with no `SHALL` and no `MUST`, or with one only in its title | Refused |
| A requirement text with `SHOULD` or `MAY` as its only keyword | Refused |
| A requirement text with `SHOULD` or `MAY` beside a `SHALL` or a `MUST` | Accepted |
| A requirement with no scenario | Refused |
| A scenario with no `WHEN` or `GIVEN`, or with no `THEN` | Refused |
| Two requirements with the same title | Refused |
| A `###` heading below `## Requirements` that is no `### Requirement:` | Refused |
| A Purpose of less than 50 characters | Refused |
| A scenario of any length | Accepted |
| A fenced code block of any length in a requirement | Accepted, and not counted |
| A table in a requirement | Accepted, and counted in the 500 characters |
| Numbered sentences in a requirement | Accepted, and counted |
| `###` headings in `## Purpose` | Accepted |
| A `##` section other than Purpose and Requirements | Accepted, but do not use one |

The requirement text is the text between the title and the first scenario. It
includes the lists and the tables, and not the fenced code blocks.

An archive keeps all the text of a spec that its change does not name. It also
keeps the `###` headings of the Purpose. An extra `##` section stops the removal
of a capability by an archive. For this reason, the Purpose holds the scope and
the known gaps.

## Where each part goes

| Part of the old spec | Place in the new spec |
| --- | --- |
| Frontmatter | Nowhere. The Git history of `specs/` holds it. |
| Title, `# ...` | The title, with the same text. |
| Text between the title and `## Scope` | The first text of `## Purpose`. |
| `## Scope`, "In" and "Out" | `### Scope` in the Purpose, as the lists "In scope" and "Out of scope". |
| Definitions, such as `## Terms` | `### Terms` in the Purpose. |
| A numbered rule | One requirement. |
| Text with no number that states behavior | One requirement. |
| A heading that groups rules | Nowhere. The order of the requirements stays. |
| A code block | The same code block, in the requirement of its rule. |
| A table | A scenario of the requirement of its rule. |
| The reason for a rule | A sentence that starts with `Reason:`, in the requirement or in the scenario that it explains. |
| An acceptance criterion | A scenario, without the test name. |
| `## Known gap` | `### Known gaps` in the Purpose, as a list. |
| Text that only tells the history | Nowhere. The Git history holds it. |
| `## Sources` | Nowhere. |

Omit `### Terms` and `### Known gaps` where the old spec has none. A known gap
that states behavior is also a rule, so give it a requirement.

The new spec has this form, with nothing else at level one or two:

```
# <title of the old spec>

## Purpose

<what the capability is for>

### Scope

In scope:

- <item>

Out of scope:

- <item> (`<capability>`).

### Terms

- **<term>**: <definition>

### Known gaps

- <gap>

## Requirements

### Requirement: <title>
<text with SHALL or MUST>

#### Scenario: <case>
- **GIVEN** <state before the event>
- **WHEN** <event>
- **THEN** <result>
- **AND** <one more result>
```

## Requirements

1. Write one requirement for each old rule. Each rule is in one requirement only.
2. Put two rules in one requirement only where they state one behavior together.
3. Give the requirement a title of two to eight words that names its behavior.
   The title is unique in the spec. It has no backtick, no vertical bar, no `#`
   and no reference.
4. Give each obligation, recommendation and option its keyword (see
   [The keywords](#the-keywords)). A sentence that only explains needs none.
5. Keep each name and value of a contract exactly:
   - a route, a field, a type of the API and an event
   - a configuration key, a flag and a status code
   - a limit and a default.
6. Replace the name of a source file, a function or a private table with the
   behavior that it has. Keep the name of a file that the user sees.
7. Keep a text that the program shows exactly.

### The keywords

A requirement uses the RFC 2119 keywords of OpenSpec, in capitals. The OpenSpec
pages [Concepts](https://github.com/Fission-AI/OpenSpec/blob/main/docs/concepts.md)
and [Writing specs](https://github.com/Fission-AI/OpenSpec/blob/main/docs/writing-specs.md)
define them:

| Keyword | Meaning |
| --- | --- |
| `SHALL`, `MUST` | An absolute requirement. The two words have one meaning, and each one is correct. |
| `SHALL NOT`, `MUST NOT` | An absolute prohibition. |
| `SHOULD`, `SHOULD NOT` | A strong recommendation. A justified exception is possible. |
| `MAY` | An option. |

An old rule states most of its behavior with no keyword. Select the keyword from
the meaning:

| The old rule | Keyword |
| --- | --- |
| It says what the program does: "The daemon stores each save." | `SHALL` or `MUST` |
| It says what the program does not do, or what a person or a client cannot do | `SHALL NOT` or `MUST NOT` |
| It gives a permission or an option: "The user can name one", "Each field is optional" | `MAY` |
| It gives a recommendation, and it permits an exception | `SHOULD` |

- Use `SHALL` or `MUST` by default. Do not make a rule weaker: a rule with no
  exception is not a `SHOULD`.
- Keep "can" where it states an ability and not a permission, such as "a host that
  can run the model".
- Write a prohibition as "The tab MUST NOT show it". "No tab MUST show it" can mean
  that nothing obliges the tab.
- Each requirement text needs one `SHALL` or `MUST`, or the validator refuses it.
  Where a rule only gives an option or a recommendation, also state what the
  program does with it. For example: "A task MAY omit the field. The daemon MUST
  accept a task without it."

### A rule of more than 500 characters

Do these steps in this order. Stop when the text fits.

1. Remove the words that repeat a different sentence. Do not remove a condition.
2. Move each special case into a scenario: its condition is the `GIVEN` and the
   `WHEN`, and its result is the `THEN`. A scenario is part of the requirement, so
   the rule stays in one requirement.
3. Move each table, and each long list of fields, into a scenario.
4. Where the rule states more than one behavior, write one requirement for each
   behavior. Each statement of the rule is in exactly one of them. The rule map
   lists each title.

"Far tasks of an approval" in the example shows step 2. "Read of a plan
document" shows step 3.

## Scenarios

1. Write one scenario or more in each requirement.
2. Write one scenario for each acceptance criterion. Give the condition and the
   result of the test. Do not give the name of the test, its file or its `::` path.
3. A criterion can name many rules. Put the part of each rule in the requirement
   of that rule.
4. A criterion can state a behavior that no rule has. Give it a requirement, and
   the key `Acceptance criteria, text <n>` in the rule map.
5. Where a requirement has no criterion, take the scenario from the rule itself.
   Do not invent a value or a result.
6. Write each scenario in the full form of OpenSpec, with its lines in this order:
   - `GIVEN`: the state before the event. Each scenario has one.
   - `WHEN`: the event. It is one action of a person, a client or the program.
   - `THEN`: the result that a person or a client can see.
   - `AND`: one more state, event or result, below the line that it continues.
7. Give in the `GIVEN` and the `WHEN` each condition that the result needs. Include
   the conditions that the rule itself has, such as "a task with `Host: local`".
   Ask if a different rule can give a different result for the same two lines. If
   it can, add the condition.
8. Name the case in the title. "A stale base" is correct. "Test 2" is not.
9. Write facts in a scenario, in the present tense. A keyword is not necessary
   there.

Where a rule and its test do not agree, keep the rule. Report the difference in
your task report.

## References

| Reference in the old spec | Form in the new spec |
| --- | --- |
| A rule of the same spec, "(rule 20)" | The requirement title: `(see "Saves only in planning")` |
| A different spec with no rule, "(030)" | The capability name: `` (`workflows`) `` |
| A rule of a different spec, "(037, rule 102)" | The marked form: `([[037:102]])` |
| Many rules of a different spec, "(037, rules 102 to 105)" | One mark for each rule: `([[037:102]], [[037:103]], [[037:104]], [[037:105]])` |
| A link to an old spec file, `[030](030-workflows.md)` | The form of the reference that it is, with no link |
| A link to a page that is no spec | The same link, with its path from the new file |

### The marked form

The marked form is `[[<number>:<key>]]`. The number has three digits and is the
number of the old spec. The key is the key of the old rule.

- Use the marked form also where the other spec has its new form already.
- Write one rule in one mark. Write no range.
- Make sure that the old spec has that rule. Report a reference to an absent rule,
  and write the capability name in its place.

A later task replaces each mark with the capability name and the requirement
title. This command finds the marks:

```sh
grep -rnE '\[\[[0-9]{3}:[^]]+\]\]' openspec/specs
```

### Superseded specs

These four specs have no capability. Refer to the spec that replaced each one:

| Superseded | Replaced by |
| --- | --- |
| 004, 005 | 030, `workflows` |
| 018 | 039, `posts-to-a-session` |
| 023 | 035, `metrics` |

Where the reference names a rule, find the same statement in the spec that
replaced it. Mark that rule. Where no rule has it, write the capability name.
Omit the reference where the text only says that something is gone.

## The key of an old rule

The map and the marked form use the same key.

| Old rule | Key | Example |
| --- | --- | --- |
| Its number is in the spec one time | The number, with its letter | `12`, `7b` |
| Its number is in the spec more than one time | The nearest heading, a comma and the number | `Running a goal, 3` |
| Its number is more than one time below one heading | The same, with its place | `Behavior, 17 (first)`, `Behavior, 17 (second)` |
| One text has a range of numbers, "19 to 22." | One key for each number of the range | `19`, `20`, `21`, `22` |
| A text with no number that states behavior | The nearest heading, `text`, and its place below that heading | `HTTP, text 2` |

The number of a rule can have spaces before it. A number in a list inside a rule
is not a rule. A range is never a key, so a reference to rule 20 finds the row
of `20`.

A list, a table, a code block or a paragraph is one text. Count from 1 below each
heading, and count only a text that states behavior. The paragraphs and the
lists that belong to a numbered rule are part of that rule.

Where a reference names a repeated number, read the other spec. Select the rule
that the sentence means.

## The rule map

Write `openspec/migration/rules/<capability>.md` in the form of
[the example](rules/plan-documents.md). It has one row for each old rule, in the
order of the old spec.

| Old rule | Requirement |
| --- | --- |
| `12` | The title of its requirement, exactly. |
| A rule with more than one requirement | Each title, with `<br>` between them. The main title is first. |
| A range of numbers with one text | One row for each number, each with the same value. |
| A rule that only points to a rule of the same spec | `None: see` and the requirement title in double quotes |
| A rule that only points to a different spec | `None: see` and the capability name in backticks |
| A rule that is gone and states no current behavior | `None: removed` |

A rule with `None` has no requirement. A number that the old spec does not use
has no row. Each requirement of the new spec is in one row or more.

### A rule that says "Removed" or "Ended"

The label does not decide. Read the text after it, and use the first line of this
table that is true:

| The text | What you write |
| --- | --- |
| It says what the program does, shows or does not have now | A requirement. Write an absence with `SHALL NOT` or `MUST NOT`. |
| It only says that other rules hold the behavior now | `None: see` and the title of that rule. For a range of rules, use the first one. |
| It only says that the rule or its number is gone | `None: removed` |

A rule can have a sentence of each kind. One sentence about the program now is
sufficient for a requirement. These are all the
rules that start with one of the two labels:

| Spec | Rule | What you write |
| --- | --- | --- |
| 008 | 19 to 22 | Four rows: `None: see` the title of rule 39 |
| 008 | 28 to 35 | Eight rows: `None: see` the title of rule 43 |
| 008 | 37 | `None: see` the title of rule 48 |
| 008 | 64 | A requirement: the console has no sidebar, and where its facts are |
| 013 | 10, 11 | A requirement each: the MCP does not have the tool |
| 014 | 10 | A requirement: the CLI does not have `task messages` |
| 015 | 107 | A requirement: no `Open` and no full view, and how a step shows its text |
| 015 | 107a | A requirement: the console has no drawer of a step |
| 015 | 128 | `None: removed` |
| 037 | 108 | A requirement: the agents store and relay no message |

### What a reference to a rule becomes

A later task reads the row of the key:

- One title: the capability name and that title.
- Many titles: the main title. Use a different title only where the sentence
  means that behavior.
- `None: see`: the title or the capability that the row names.
- `None: removed`: no reference. The task changes the sentence to say no rule.

## Language

Write Simplified Technical English (ASD-STE100):

- Write no more than 20 words in a sentence.
- Write one topic in one sentence, in the active voice.
- Use one word for one thing.
- Write "do not", "cannot" and "is not" in full.
- Write three conditions or more as a list.

## Checks

Set `c` to the capability name, and run each command from the repository root.

```sh
scripts/openspec.sh validate --all --strict

# No test path. It prints nothing.
grep -n '::' "openspec/specs/$c/spec.md"

# Each scenario has its GIVEN, WHEN and THEN lines in order. It prints nothing.
awk '/^#### Scenario: / { if (t && s != "GWT") print t; t = $0; s = "" }
  /^### / { if (t && s != "GWT") print t; t = "" }
  t && /^- \*\*(GIVEN|WHEN|THEN)\*\*/ { s = s substr($0, 5, 1) }
  END { if (t && s != "GWT") print t }' "openspec/specs/$c/spec.md"

# The map and the spec have the same titles. It prints nothing.
diff <(sed -n 's/^### Requirement: //p' "openspec/specs/$c/spec.md" | sort) \
  <(awk -F ' [|] ' '/^\| / && ++n > 2 { sub(/ \|$/, "", $2); gsub(/<br>/, "\n", $2); print $2 }' \
    "openspec/migration/rules/$c.md" | grep -v '^None: ' | sort -u)
```

Then count the old rules and the rows of the map. The two numbers are equal. A
range counts as one rule for each of its numbers.
