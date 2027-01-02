import { describe, expect, it } from "vitest"

import { workflowLanguage } from "./workflow-language"

/** Each classified piece of `document`, as its text and its kind. */
function pieces(document: string): [string, string][] {
  const cursor = workflowLanguage.parser.parse(document).cursor()
  const found: [string, string][] = []
  while (cursor.next()) {
    if (cursor.name !== "punctuation" && cursor.name !== "bracket")
      found.push([document.slice(cursor.from, cursor.to), cursor.name])
  }
  return found
}

describe("the workflow language", () => {
  it("classifies a YAML document", () => {
    const document = [
      "# For the release",
      "name: develop-review",
      "steps:",
      "  - id: develop # the first one",
      "    description: Build the task.",
      "    ranks: [balanced, fast]",
      "    gate: committed",
      "  - include: finish",
    ].join("\n")

    expect(pieces(document)).toEqual([
      ["# For the release", "comment"],
      ["name", "keyword"],
      ["develop-review", "variableName"],
      ["steps", "keyword"],
      ["id", "keyword"],
      ["develop", "propertyName"],
      ["# the first one", "comment"],
      ["description", "keyword"],
      ["Build the task.", "content"],
      ["ranks", "keyword"],
      ["balanced", "string"],
      ["fast", "string"],
      ["gate", "keyword"],
      ["committed", "string"],
      ["include", "keyword"],
      ["finish", "variableName"],
    ])
  })

  it("takes each line of a folded description as the description", () => {
    const document = [
      "description: >",
      "  Build it:",
      "  # not a comment",
      "title: Say it: twice",
      "skills:",
      "  - coding",
    ].join("\n")

    expect(pieces(document)).toEqual([
      ["description", "keyword"],
      ["Build it:", "content"],
      ["# not a comment", "content"],
      ["title", "keyword"],
      ["Say it: twice", "content"],
      ["skills", "keyword"],
      ["coding", "string"],
    ])
  })
})
