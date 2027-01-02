import { describe, expect, it } from "vitest"

import { workflowCompletionsAt, workflowHoverAt } from "./workflow-help"

const SKILLS = [
  { name: "coding", summary: "Build the task whole and prove it with tests." },
  { name: "code-review", summary: "Review the diff for correctness." },
  { name: "merge", summary: "Rebase, run the suite and land the branch." },
  { name: "orchestration", summary: "Plan the work and staff it." },
  { name: "pr-reviewer", summary: "What a reviewer pull request session loads." },
  { name: "explainer", summary: "What an explanation of a change loads." },
]
const WORKFLOWS = [
  { name: "demo", description: "This document." },
  { name: "finish", description: "Review and land." },
  { name: "plain" },
]
const CATALOGS = { skills: SKILLS, workflows: WORKFLOWS }

/** The offers for `doc`, whose one `|` is the cursor. */
function offers(doc: string) {
  const at = doc.indexOf("|")
  return workflowCompletionsAt(doc.replace("|", ""), at, CATALOGS)
}

function labels(doc: string): string[] {
  return offers(doc)?.options.map((option) => option.label) ?? []
}

/** `doc` after the user takes the offer `label`. */
function taken(doc: string, label: string): string {
  const match = offers(doc)
  const text = doc.replace("|", "")
  if (!match?.options.some((option) => option.label === label)) throw new Error(`no ${label}`)
  return text.slice(0, match.from) + label + text.slice(match.to)
}

/** A document with two steps, and `lines` in the second one. */
function inReview(...lines: string[]): string {
  return [
    "name: demo",
    "steps:",
    "  - id: develop",
    "    title: Develop",
    "  - id: review",
    ...lines.map((line) => `    ${line}`),
  ].join("\n")
}

/** A document with one step, and `lines` in it. */
function inFirst(...lines: string[]): string {
  return ["name: demo", "steps:", "  - id: a", ...lines.map((line) => `    ${line}`)].join("\n")
}

const STEP_KEYS = [
  "title:",
  "description:",
  "skills:",
  "ranks:",
  "session:",
  "gate:",
  "subflow:",
  "parallel:",
]

describe("the keys", () => {
  it("offers the keys of each form", () => {
    expect(labels(inReview("|"))).toEqual(STEP_KEYS)
    expect(labels(inReview("parallel:", "  - id: one", "  - id: two", "|"))).toEqual([
      "title:",
      "description:",
    ])
    expect(labels(inReview("parallel:", "  - id: one", "    |", "  - id: two"))).toEqual([
      "title:",
      "description:",
      "skills:",
      "ranks:",
    ])
    expect(labels(`${inReview("gate: merged")}\n  - include: finish\n    |`)).toEqual([])
  })

  it("offers the top keys that the document does not have", () => {
    expect(labels("|")).toEqual(["name:", "description:", "steps:"])
    expect(labels("name: demo\n|")).toEqual(["description:", "steps:"])
    expect(labels("|\nsteps:\n  - id: a")).toEqual(["name:", "description:"])
    expect(labels("name: |")).toEqual([])
    expect(labels("description: De|")).toEqual([])
  })

  it("offers id and include at the start of an entry", () => {
    expect(labels("name: demo\nsteps:\n  - |")).toEqual(["id:", "include:"])
    expect(labels("name: demo\nsteps:\n  - in|")).toEqual(["include:"])
    expect(labels(inReview("parallel:", "  - |"))).toEqual(["id:"])
  })

  it("offers no session in the first step", () => {
    expect(labels(inFirst("|"))).toEqual(STEP_KEYS.filter((key) => key !== "session:"))
  })

  it("offers no key that the step has, above or below the cursor", () => {
    const offered = labels(inReview("skills: [coding]", "|", "gate: pushed"))
    expect(offered).toEqual(["title:", "description:", "ranks:", "session:", "subflow:"])
  })

  it("keeps ranks and session apart", () => {
    for (const key of ["ranks: [fast]", "session: develop"]) {
      const offered = labels(inReview(key, "|"))
      expect(offered).not.toContain("ranks:")
      expect(offered).not.toContain("session:")
      expect(offered).toContain("gate:")
    }
  })

  it("counts the keys of the current step alone", () => {
    const doc = "name: demo\nsteps:\n  - id: a\n    ranks: [fast]\n  - id: b\n    |"
    expect(labels(doc)).toContain("ranks:")
  })

  it("filters by what is typed, with case", () => {
    expect(labels(inFirst("ra|"))).toEqual(["ranks:"])
    expect(labels(inFirst("Ra|"))).toEqual([])
    expect(labels(inFirst("Skills: [|]"))).toEqual([])
  })

  it("replaces a key that is there whole", () => {
    expect(taken("name: demo\nsteps:\n  - id: a\n    sk|ills: [coding]", "skills:")).toBe(
      "name: demo\nsteps:\n  - id: a\n    skills: [coding]",
    )
  })

  it("works after blank lines and comments", () => {
    const doc = "\n\n# For the release\nname: demo\nsteps:\n  - id: a\n\n    # why\n    |"
    expect(labels(doc)).toContain("skills:")
  })

  it("reads a list that stands in the column of its key", () => {
    const doc = "name: demo\nsteps:\n- id: a\n  title: Alpha\n- id: b\n  session: |"
    expect(offers(doc)?.options).toEqual([{ label: "a", detail: "Alpha" }])
  })

  it("offers nothing in a text", () => {
    expect(labels(inFirst("description: Build the |"))).toEqual([])
    expect(labels(inFirst("description: >", "  Build the", "  |"))).toEqual([])
    expect(labels(inFirst("# ra|"))).toEqual([])
  })
})

describe("the values", () => {
  it("offers each rank that the list does not name", () => {
    expect(labels(inFirst("ranks: [|]"))).toEqual([
      "fast",
      "balanced",
      "frontier",
      "flagship",
      "local",
    ])
    for (const line of ["ranks: [balanced, |", "ranks: [|, balanced]"]) {
      expect(labels(inFirst(line))).toContain("frontier")
      expect(labels(inFirst(line))).not.toContain("balanced")
    }
    expect(labels(inFirst("ranks:", "  - balanced", "  - |"))).toEqual([
      "fast",
      "frontier",
      "flagship",
      "local",
    ])
  })

  it.each([
    ["ranks: [fr|ontier, local]", "frontier"],
    ["ranks: [balanced, fr|ontier, local]", "frontier"],
    ["ranks: [balanced, frontier, lo|cal]", "local"],
  ])("replaces the whole word in %s", (line, rank) => {
    const doc = inFirst(line)
    expect(labels(doc)).toEqual([rank])
    expect(taken(doc, rank)).toBe(doc.replace("|", ""))
  })

  it("offers the gates that can stand together", () => {
    expect(labels(inFirst("gate: |"))).toEqual([
      "committed",
      "pushed",
      "merged",
      "request-merged",
      "landed",
      "approved",
    ])
    expect(labels(inFirst("gate: [committed, |]"))).toEqual(["approved"])
    expect(labels(inFirst("gate: [|, approved]"))).toEqual(["committed", "pushed"])
    expect(labels(inFirst("gate: [merged, |]"))).toEqual([])
    expect(labels(inFirst("gate:", "  - pushed", "  - |"))).toEqual(["approved"])
  })

  it("offers a fan-out step no gate that waits for a landing", () => {
    expect(labels(inFirst("gate: |", "subflow:", "  - id: b"))).toEqual([
      "committed",
      "pushed",
      "approved",
    ])
  })

  it("offers a session of the same list", () => {
    const doc = [
      "name: demo",
      "steps:",
      "  - id: specify",
      "    title: Specify",
      "  - id: plan",
      "    subflow:",
      "      - id: develop",
      "        title: Develop",
      "      - id: land",
      "        session: |",
      "  - id: close",
    ].join("\n")
    expect(offers(doc)?.options).toEqual([{ label: "develop", detail: "Develop" }])
  })

  it("offers each earlier step that a session can name, one time", () => {
    const step = (id: string, ...lines: string[]) =>
      [`  - id: ${id}`, ...lines.map((line) => `    ${line}`)].join("\n")
    const doc = [
      "name: demo\nsteps:",
      step("Develop"),
      step("a", "title: Alpha"),
      step("a", "title: Again"),
      step("b", "title: Beta", "session: a"),
      step("checks", "parallel:", "  - id: one", "  - id: two"),
      step("c", "title: Gamma"),
      step("d", "title: Delta", "session: |"),
      step("e", "title: Echo"),
    ].join("\n")
    expect(offers(doc)?.options).toEqual([
      { label: "a", detail: "Alpha" },
      { label: "c", detail: "Gamma" },
    ])
    expect(labels(inFirst("session: |"))).toEqual([])
  })

  it("offers the skills that can staff the step, with their summaries", () => {
    expect(offers(inFirst("skills: [|]"))?.options).toEqual([
      { label: "coding", detail: SKILLS[0]?.summary },
      { label: "code-review", detail: SKILLS[1]?.summary },
      { label: "merge", detail: SKILLS[2]?.summary },
    ])
    expect(labels(inFirst("skills: [coding, |, merge]"))).toEqual(["code-review"])
    expect(labels(inFirst("skills: [coding, cod|]"))).toEqual(["code-review"])
    expect(labels(inFirst("skills: [|]", "subflow:", "  - id: b"))).toContain("orchestration")
  })

  it("offers the other workflows after include", () => {
    expect(offers("name: demo\nsteps:\n  - include: |")?.options).toEqual([
      { label: "finish", detail: "Review and land." },
      { label: "plain", detail: undefined },
    ])
    expect(labels("name: demo\nsteps:\n  - include: fi|")).toEqual(["finish"])
  })

  it.each([
    ["a second gate", inReview("gate: committed", "gate: |")],
    ["ranks beside a session", inReview("session: develop", "ranks: [|")],
    ["a session beside ranks", inReview("ranks: [fast]", "session: |")],
    ["a gate of a member", inReview("parallel:", "  - id: one", "    gate: |")],
  ])("offers no value for %s", (_case, doc) => {
    expect(labels(doc)).toEqual([])
  })
})

describe("the explanations", () => {
  /** The help over `needle` in `line`, a line of the first step. */
  function hover(line: string, needle: string): string | undefined {
    const doc = inFirst(line)
    return workflowHoverAt(doc, doc.lastIndexOf(needle) + 1, CATALOGS)?.text
  }

  it("explains each key that the editor offers", () => {
    for (const key of STEP_KEYS) expect(hover(`${key} x`, key.slice(0, -1))).toBeTruthy()
    for (const doc of ["name: x", "description: x", "steps:", "steps:\n  - include: x"])
      expect(workflowHoverAt(doc, doc.search(/\w+:[^:]*$/) + 1, CATALOGS)?.text).toBeTruthy()
  })

  it("says that a session step runs in the session of the named step", () => {
    expect(hover("session: develop", "session")).toContain("runs in the session of that step")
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
  ])("explains the rank %s", (rank, text) => {
    expect(hover(`ranks: [${rank}]`, rank)).toBe(text)
    expect(hover(`ranks: [x,${rank}]`, rank)).toBe(text)
  })

  it.each([
    ["committed", "Committed means at least one commit past the base, with a clean worktree."],
    ["pushed", "Pushed means the remote holds the branch tip."],
    [
      "merged",
      "Merged means the supplied merge commit and the task branch are ancestors of the base branch.",
    ],
    ["request-merged", "Request-merged means a fresh forge read says the task's request merged."],
    ["landed", "Landed means the task landed in the way that its repository asks for."],
    ["approved", "Approved means the task waits until the user approves the step."],
  ])("explains the gate %s", (gate, text) => {
    expect(hover(`gate: ${gate}`, gate)).toBe(text)
  })

  it("shows the summary of a skill, and says when there is none", () => {
    expect(hover("skills: [coding, code-review]", "code-review")).toBe(SKILLS[1]?.summary)
    expect(hover("skills: [made-up]", "made-up")).toBe("No skill is called made-up")
  })

  it("shows nothing over a text or a comment", () => {
    expect(hover("description: Build the ranks.", "ranks")).toBeUndefined()
    expect(hover("# ranks: x", "ranks")).toBeUndefined()
  })
})
