import { describe, expect, it } from "vitest"

import { workflowCompletionsAt, workflowHoverAt } from "./workflow-help"

const skills = [
  { name: "coding", summary: "Build the task whole and prove it with tests." },
  { name: "code-review", summary: "Review the diff for correctness." },
  { name: "merge", summary: "Rebase, run the suite and land the branch." },
  { name: "orchestration", summary: "The orchestrator's own skill." },
  { name: "pr-reviewer", summary: "What a reviewer pull request session loads." },
  { name: "explainer", summary: "What an explanation of a change loads." },
]

const HEAD = "workflow demo\n  develop[Develop]\n    Build it.\n"
/** A second column, so `session:` has an earlier column to name. */
const HEAD2 = "workflow demo\n  develop[Develop]\n  review[Review]\n"

/** The document `head`, then `line`, with the cursor at the end of `line`. */
function completionsAfter(head: string, line: string) {
  return workflowCompletionsAt(head + line, head.length + line.length, skills)
}

/** Cursor sits right after `before`; `after` is whatever follows it on the line. */
function completionsAt(before: string, after = "", head = HEAD, tail = "") {
  return workflowCompletionsAt(head + before + after + tail, head.length + before.length, skills)
}

/** Hover over `needle` in `line`, a body line of the first column. */
function hoverOn(line: string, needle: string) {
  return workflowHoverAt(HEAD + line, HEAD.length + line.indexOf(needle), skills)
}

describe("workflowCompletionsAt", () => {
  it("offers the body keys at the start of a body line", () => {
    const match = completionsAt("    ", "", HEAD2)
    expect(match?.options.map((o) => o.label)).toEqual(["skills:", "ranks:", "session:", "gate:"])
  })

  it("offers no session: key where no earlier column can be named", () => {
    expect(completionsAt("    ")?.options.map((o) => o.label)).toEqual([
      "skills:",
      "ranks:",
      "gate:",
    ])
    const head = "workflow demo\n  a[A]\n  b[B]\n    session: a\n  c[C]\n"
    const labels = completionsAfter(head, "    ")?.options.map((o) => o.label)
    expect(labels).toContain("session:")
  })

  it("offers only kebab-case, distinct earlier column ids after session:", () => {
    const head =
      "workflow demo\n  Develop[Develop]\n  a[Alpha]\n  a[Again]\n  b[Beta]\n  c[Gamma]\n"
    expect(completionsAfter(head, "    session: ")?.options).toEqual([
      { label: "a", detail: "Alpha" },
      { label: "b", detail: "Beta" },
    ])
  })

  it("offers no value after ranks: in a column with session:, or after session: in one with ranks:", () => {
    expect(completionsAfter(`${HEAD2}    session: develop\n`, "    ranks: ")).toBeNull()
    expect(completionsAfter(`${HEAD2}    ranks: fast\n`, "    session: ")).toBeNull()
  })

  it("offers no value on a line whose key the column already has", () => {
    const head = `${HEAD}    gate: committed\n`
    expect(completionsAfter(head, "    gate: ")).toBeNull()
    expect(completionsAfter(`${HEAD}    ranks: fast\n`, "    ranks: ")).toBeNull()
    expect(completionsAfter(`${HEAD}    skills: coding\n`, "    skills: ")).toBeNull()
    expect(completionsAfter(`${HEAD2}    session: develop\n`, "    session: ")).toBeNull()
  })

  it("filters the body keys by what is already typed", () => {
    const match = completionsAt("    ra")
    expect(match?.options.map((o) => o.label)).toEqual(["ranks:"])
  })

  it("offers nothing on the workflow line", () => {
    expect(workflowCompletionsAt("workflow ", 9, skills)).toBeNull()
  })

  it("offers the rank words after ranks:", () => {
    const match = completionsAt("    ranks: ")
    expect(match?.options.map((o) => o.label)).toEqual([
      "fast",
      "balanced",
      "frontier",
      "flagship",
      "local",
    ])
  })

  it("filters rank words by what is already typed", () => {
    const match = completionsAt("    ranks: fa")
    expect(match?.options.map((o) => o.label)).toEqual(["fast"])
  })

  it("offers rank words after a comma, excluding the one the line already names", () => {
    const match = completionsAt("    ranks: balanced, ")
    const labels = match?.options.map((o) => o.label) ?? []
    expect(labels).not.toContain("balanced")
    expect(labels).toContain("frontier")
  })

  it("excludes a rank already named later on the line, inserting before it", () => {
    const match = completionsAt("    ranks: ", ", balanced")
    const labels = match?.options.map((o) => o.label) ?? []
    expect(labels).not.toContain("balanced")
    expect(labels).toContain("frontier")
  })

  it("ends a rank completion at the end of the token the cursor sits inside, in the first segment", () => {
    const line = "    ranks: frontier, local"
    const match = completionsAt("    ranks: fr", "ontier, local")
    expect(match?.options.map((o) => o.label)).toEqual(["frontier"])
    expect(
      `${line.slice(0, (match?.from ?? 0) - HEAD.length)}frontier${line.slice((match?.to ?? 0) - HEAD.length)}`,
    ).toBe(line)
  })

  it("ends a rank completion at the end of the token the cursor sits inside, in a middle segment", () => {
    const line = "    ranks: balanced, frontier, local"
    const match = completionsAt("    ranks: balanced, fr", "ontier, local")
    expect(match?.options.map((o) => o.label)).toEqual(["frontier"])
    expect(
      `${line.slice(0, (match?.from ?? 0) - HEAD.length)}frontier${line.slice((match?.to ?? 0) - HEAD.length)}`,
    ).toBe(line)
  })

  it("ends a rank completion at the end of the token the cursor sits inside, in the last segment", () => {
    const line = "    ranks: balanced, frontier, local"
    const match = completionsAt("    ranks: balanced, frontier, lo", "cal")
    expect(match?.options.map((o) => o.label)).toEqual(["local"])
    expect(
      `${line.slice(0, (match?.from ?? 0) - HEAD.length)}local${line.slice((match?.to ?? 0) - HEAD.length)}`,
    ).toBe(line)
  })

  it("offers the gate words after gate:", () => {
    const match = completionsAt("    gate: ")
    expect(match?.options.map((o) => o.label)).toEqual([
      "committed",
      "pushed",
      "merged",
      "request-merged",
    ])
  })

  it("offers skill names after skills:, with each summary as the detail", () => {
    const match = completionsAt("    skills: ")
    expect(match?.options).toEqual([
      { label: "coding", detail: skills[0]?.summary },
      { label: "code-review", detail: skills[1]?.summary },
      { label: "merge", detail: skills[2]?.summary },
    ])
  })

  it("never offers orchestration, pr-reviewer or explainer", () => {
    const match = completionsAt("    skills: ")
    const labels = match?.options.map((o) => o.label) ?? []
    expect(labels).not.toContain("orchestration")
    expect(labels).not.toContain("pr-reviewer")
    expect(labels).not.toContain("explainer")
  })

  it("offers skill names after a comma, excluding the one the line already names", () => {
    const match = completionsAt("    skills: coding, ")
    const labels = match?.options.map((o) => o.label) ?? []
    expect(labels).not.toContain("coding")
    expect(labels).toContain("code-review")
  })

  it("filters skill names by the partial word after the comma", () => {
    const match = completionsAt("    skills: coding, cod")
    expect(match?.options.map((o) => o.label)).toEqual(["code-review"])
  })

  it("excludes a skill already named later on the line, inserting before it", () => {
    const match = completionsAt("    skills: ", ", coding")
    const labels = match?.options.map((o) => o.label) ?? []
    expect(labels).not.toContain("coding")
    expect(labels).toContain("code-review")
  })

  it("excludes skills named on both sides, inserting between them", () => {
    const match = completionsAt("    skills: coding, ", ", merge")
    const labels = match?.options.map((o) => o.label) ?? []
    expect(labels).not.toContain("coding")
    expect(labels).not.toContain("merge")
    expect(labels).toContain("code-review")
  })

  it("finds the workflow header after leading blank lines", () => {
    const doc = "\n\nworkflow demo\n  develop[Develop]\n    "
    expect(workflowCompletionsAt(doc, doc.length, skills)?.options).toHaveLength(3)
    const header = "\n\nworkflow "
    expect(workflowCompletionsAt(header, header.length, skills)).toBeNull()
  })

  it("matches keys with case", () => {
    expect(completionsAt("    Ra")).toBeNull()
    expect(completionsAt("    Skills: ")).toBeNull()
  })

  it("offers no key the column already has", () => {
    const labels = completionsAt(
      "    ",
      "",
      `${HEAD2}    skills: coding\n`,
      "\n    gate: pushed",
    )?.options.map((o) => o.label)
    expect(labels).toEqual(["ranks:", "session:"])
  })

  it("keeps ranks and session apart", () => {
    const withSession = completionsAt("    ", "", `${HEAD2}    session: x\n`)
    expect(withSession?.options.map((o) => o.label)).toEqual(["skills:", "gate:"])
    const withRanks = completionsAt("    ", "", `${HEAD2}    ranks: fast\n`)
    expect(withRanks?.options.map((o) => o.label)).toEqual(["skills:", "gate:"])
  })

  it("counts keys of the current column alone", () => {
    const head = `${HEAD}    ranks: fast\n  review[Review]\n`
    expect(completionsAt("    ", "", head)?.options.map((o) => o.label)).toEqual([
      "skills:",
      "ranks:",
      "session:",
      "gate:",
    ])
  })

  it("offers earlier columns without a session after session:", () => {
    const head =
      "workflow demo\n  a[Alpha]\n  b[Beta]\n    session: a\n  c[Gamma]\n    ranks: fast\n  d[Delta]\n"
    const doc = `${head}    session: \n  e[Echo]\n`
    const match = workflowCompletionsAt(doc, head.length + "    session: ".length, skills)
    expect(match?.options).toEqual([
      { label: "a", detail: "Alpha" },
      { label: "c", detail: "Gamma" },
    ])
  })

  it("offers no session value in the first column", () => {
    expect(completionsAt("    session: ")).toBeNull()
  })

  it("offers nothing past a description line", () => {
    expect(completionsAt("    Build the task")).toBeNull()
  })
})

describe("workflowHoverAt", () => {
  it("explains the skills key", () => {
    const line = "    skills: coding"
    const match = hoverOn(line, "skills")
    expect(match?.text).toBe(
      "Names the skills this column's agent loads, comma-separated, from the skill catalog.",
    )
  })

  it("says a session column runs in the session of the named column", () => {
    const text = hoverOn("    session: develop", "session")?.text
    expect(text).toContain("runs in the session of")
    expect(text).not.toContain("changes no run yet")
  })

  it("shows nothing on a header that follows blank lines", () => {
    expect(workflowHoverAt("\n\nworkflow demo", 4, skills)).toBeNull()
  })

  it("explains the ranks key", () => {
    const line = "    ranks: balanced"
    const match = hoverOn(line, "ranks")
    expect(match?.text).toContain("fast, balanced, frontier, flagship and local")
  })

  it("explains the gate key", () => {
    const line = "    gate: committed"
    const match = hoverOn(line, "gate")
    expect(match?.text).toContain("committed, pushed, merged or request-merged")
  })

  it.each([
    [
      "flagship",
      "Flagship means the vendor's most capable and most costly model, for the hardest work only.",
    ],
    ["frontier", "Frontier means a highly capable model, for hard work."],
    ["balanced", "Balanced means the default for most tasks."],
    ["fast", "Fast means the cheapest model that still earns a task."],
    ["local", "Local means off the ladder, staffed only where a task names it."],
  ])("explains the rank value %s", (value, text) => {
    const line = `    ranks: ${value}`
    const match = hoverOn(line, value)
    expect(match?.text).toBe(text)
  })

  it("explains a rank value named among others on the same ranks: line", () => {
    const line = "    ranks: balanced, frontier"
    const match = hoverOn(line, "frontier")
    expect(match?.text).toBe("Frontier means a highly capable model, for hard work.")
  })

  it.each([
    ["committed", "Committed means at least one commit past the base, with a clean worktree."],
    ["pushed", "Pushed means the remote holds the branch tip."],
    [
      "merged",
      "Merged means the supplied merge commit and the task branch are ancestors of the base branch.",
    ],
    ["request-merged", "Request-merged means a fresh forge read says the task's request merged."],
  ])("explains the gate value %s", (value, text) => {
    const line = `    gate: ${value}`
    const match = hoverOn(line, value)
    expect(match?.text).toBe(text)
  })

  it("explains a rank value directly after the colon, with no space", () => {
    const line = "    ranks:fast"
    const match = hoverOn(line, "fast")
    expect(match?.text).toBe("Fast means the cheapest model that still earns a task.")
  })

  it("explains a gate value directly after the colon, with no space", () => {
    const line = "    gate:merged"
    const match = hoverOn(line, "merged")
    expect(match?.text).toBe(
      "Merged means the supplied merge commit and the task branch are ancestors of the base branch.",
    )
  })

  it("explains a skill name directly after the colon, with no space", () => {
    const line = "    skills:coding"
    const match = hoverOn(line, "coding")
    expect(match?.text).toBe(skills[0]?.summary)
  })

  it("shows a known skill's summary", () => {
    const line = "    skills: coding, code-review"
    const match = hoverOn(line, "code-review")
    expect(match?.text).toBe(skills[1]?.summary)
  })

  it("says when the catalog has no such skill", () => {
    const line = "    skills: made-up"
    const match = hoverOn(line, "made-up")
    expect(match?.text).toBe("No skill is called made-up")
  })

  it("shows nothing on the workflow line", () => {
    const line = "workflow develop-review-merge"
    expect(workflowHoverAt(line, 3, skills)).toBeNull()
  })

  it("shows nothing off a key, value or skill name", () => {
    const line = "    Build the task on its branch."
    expect(hoverOn(line, "task")).toBeNull()
  })
})
