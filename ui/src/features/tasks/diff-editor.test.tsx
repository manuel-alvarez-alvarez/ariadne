// @vitest-environment jsdom

/**
 * The two line-number columns, which are the one thing about the viewer that a
 * reader can check against a checkout.
 *
 * The document CodeMirror shows is the file's hunks stitched together, so
 * neither column can be inferred from it: the new numbers are carried
 * alongside, the old ones with them, and the deleted lines are widgets between
 * the lines of the document. What the editor draws from those has nothing pure
 * to assert, which is why this renders it rather than testing
 * `buildDiffDocuments` again.
 */

import { render } from "@testing-library/react"
import { expect, it } from "vitest"

import { DiffEditor, type InlineBlock } from "./diff-editor"
import { type DiffFile, parseUnifiedDiff } from "./diff-parse"

/** A hunk far enough down the file that its numbers cannot be an accident. */
const DIFF = `diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -10,4 +10,4 @@
 keep
-gone
-also gone
+added
+more
`

function fileOf(diff: string): DiffFile {
  const file = parseUnifiedDiff(diff).files[0]
  if (!file) throw new Error("the diff has no file")
  return file
}

/**
 * What one gutter column reads, top to bottom, a string per row. The spacer
 * that gives the column its width is hidden and is not one of them.
 */
function column(container: HTMLElement, which: "old" | "new"): string[] {
  const gutter = container.querySelector(`.cm-${which}LineNumbers`)
  if (!gutter) throw new Error(`no ${which} line-number column`)
  return [...gutter.querySelectorAll<HTMLElement>(".cm-gutterElement")]
    .filter((element) => element.style.visibility !== "hidden")
    .map((element) => element.textContent ?? "")
}

it("numbers both sides, and leaves the added lines out of the old one", () => {
  const { container } = render(<DiffEditor file={fileOf(DIFF)} wrap={false} />)

  // The old column has a row for each deleted line as well as one per line of
  // the document, blank for the two added ones. The new column has only the
  // document's own lines, and is spaced against them.
  expect(column(container, "old")).toEqual(["10", "11", "12", "", ""])
  expect(column(container, "new")).toEqual(["10", "11", "12"])
})

it("numbers a file whose every line is added, which has no old side at all", () => {
  const added = `diff --git a/new.txt b/new.txt
new file mode 100644
--- /dev/null
+++ b/new.txt
@@ -0,0 +1,2 @@
+one
+two
`
  const { container } = render(<DiffEditor file={fileOf(added)} wrap={false} />)

  expect(column(container, "old")).toEqual(["", ""])
  expect(column(container, "new")).toEqual(["1", "2"])
})

it("marks the lines of the new side a focus names", () => {
  const { container } = render(
    <DiffEditor file={fileOf(DIFF)} wrap={false} focus={{ side: "new", start: 11, end: 12 }} />,
  )

  const marked = [...container.querySelectorAll(".cm-focusLine")].map((line) => line.textContent)
  expect(marked).toEqual(["added", "more"])
})

it("marks a context line by its number on the old side, and the nearest line for a deleted one", () => {
  const context = render(
    <DiffEditor file={fileOf(DIFF)} wrap={false} focus={{ side: "old", start: 10, end: 10 }} />,
  )
  expect(
    [...context.container.querySelectorAll(".cm-focusLine")].map((l) => l.textContent),
  ).toEqual(["keep"])
  context.unmount()

  // Old lines 11 and 12 were deleted, so no line of the document has them: the last line stands in.
  const deleted = render(
    <DiffEditor file={fileOf(DIFF)} wrap={false} focus={{ side: "old", start: 11, end: 12 }} />,
  )
  expect(
    [...deleted.container.querySelectorAll(".cm-focusLine")].map((l) => l.textContent),
  ).toEqual(["more"])
})

it("lets the editor measure its text in a frame, which jsdom has no text rectangles for", async () => {
  render(
    <DiffEditor file={fileOf(DIFF)} wrap={false} focus={{ side: "new", start: 11, end: 11 }} />,
  )

  // The editor measures in the next animation frame; a second one is after it.
  const frame = () => new Promise((resolve) => requestAnimationFrame(resolve))
  await frame()
  await frame()
})

/** What the editor draws, top to bottom: a hunk header as `@@`, a block by its text. */
function drawn(container: HTMLElement): string[] {
  const rows = container.querySelectorAll(
    ".cm-hunkHeader, .cm-inlineBlock, .cm-deletedLine, .cm-line",
  )
  return [...rows].map((row) =>
    row.matches(".cm-hunkHeader") ? "@@" : (row.textContent ?? "").trim(),
  )
}

function block(
  side: InlineBlock["side"],
  line: number,
  place: InlineBlock["place"] = "above",
): InlineBlock {
  const name = `[${place} ${side} ${line}]`
  return { key: name, side, line, place, content: name }
}

it("draws a block above or below its line, on either side, and under the header of its hunk", () => {
  const blocks = [block("new", 10), block("new", 11), block("old", 10, "below"), block("old", 12)]
  const { container } = render(<DiffEditor file={fileOf(DIFF)} wrap={false} blocks={blocks} />)

  expect(drawn(container)).toEqual([
    "@@",
    "[above new 10]",
    "keep",
    "[below old 10]",
    "gone",
    "[above old 12]",
    "also gone",
    "[above new 11]",
    "added",
    "more",
  ])
  // A block takes no number, and leaves the ones of the deleted lines as they are.
  expect(column(container, "old").join("")).toBe("101112")
})

it("draws a block between two lines of a deleted file", () => {
  const deleted = `diff --git a/old.txt b/old.txt
deleted file mode 100644
--- a/old.txt
+++ /dev/null
@@ -1,3 +0,0 @@
-one
-two
-three
`
  const { container } = render(
    <DiffEditor file={fileOf(deleted)} wrap={false} blocks={[block("old", 2, "below")]} />,
  )

  expect(drawn(container)).toEqual(["@@", "one", "two", "[below old 2]", "three"])
  expect(column(container, "old").join("")).toBe("123")
  expect(container.querySelectorAll(".cm-removedLine")).toHaveLength(3)
})

it("takes new blocks in the editor it has", () => {
  const file = fileOf(DIFF)
  const { container, rerender } = render(<DiffEditor file={file} wrap={false} />)
  const editor = container.querySelector(".cm-editor")

  rerender(<DiffEditor file={file} wrap={false} blocks={[block("new", 12, "below")]} />)

  expect(drawn(container).slice(-2)).toEqual(["more", "[below new 12]"])
  expect(container.querySelector(".cm-editor")).toBe(editor)
})

it("moves and removes the blocks among deleted lines, and leaves the lines", () => {
  const file = fileOf(DIFF)
  const lines = ["@@", "keep", "gone", "also gone", "added", "more"]
  const { container, rerender } = render(
    <DiffEditor file={file} wrap={false} blocks={[block("old", 11)]} />,
  )
  expect(drawn(container)).toEqual([...lines.slice(0, 2), "[above old 11]", ...lines.slice(2)])

  rerender(<DiffEditor file={file} wrap={false} blocks={[block("old", 12, "below")]} />)
  expect(drawn(container)).toEqual([...lines.slice(0, 4), "[below old 12]", ...lines.slice(4)])

  rerender(<DiffEditor file={file} wrap={false} />)
  expect(drawn(container)).toEqual(lines)
})

it("draws a block at a deleted line with nothing after it", () => {
  const end = `diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,3 +1 @@
 keep
-gone
-also gone
`
  const { container } = render(
    <DiffEditor file={fileOf(end)} wrap={false} blocks={[block("old", 3)]} />,
  )

  const rows = drawn(container)
  expect(rows.slice(rows.indexOf("gone"), rows.indexOf("also gone") + 1)).toEqual([
    "gone",
    "[above old 3]",
    "also gone",
  ])
})

it("keeps both sides of a change to or from one blank line", () => {
  const change = (from: string, to: string) => `diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-${from}
+${to}
`
  const blocks = [block("old", 1), block("new", 1)]
  const emptied = render(
    <DiffEditor file={fileOf(change("text", ""))} wrap={false} blocks={blocks} />,
  )
  expect(drawn(emptied.container)).toEqual(["@@", "[above old 1]", "text", "[above new 1]", ""])
  emptied.unmount()

  const filled = render(
    <DiffEditor file={fileOf(change("", "text"))} wrap={false} blocks={blocks} />,
  )
  expect(drawn(filled.container)).toEqual(["@@", "[above old 1]", "", "[above new 1]", "text"])
})

it("draws the rows of the hunks among repeated lines, with each block at its own", () => {
  // Another diff of the same text can pair the lines so that old line 14 is the deleted one.
  const repeated = `diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,6 +1,7 @@
 a
 a
 a
+a
 b
 c
 a
@@ -13,4 +14,3 @@
 c
 a
 a
-a
`
  const blocks = [block("new", 4), block("old", 16), block("old", 16, "below")]
  const { container } = render(<DiffEditor file={fileOf(repeated)} wrap={false} blocks={blocks} />)

  expect(drawn(container)).toEqual([
    ...["@@", "a", "a", "a", "[above new 4]", "a", "b", "c", "a"],
    ...["@@", "c", "a", "a", "[above old 16]", "a", "[below old 16]"],
  ])
  expect([...container.querySelectorAll(".cm-deletedLine")]).toHaveLength(1)
  expect(column(container, "old").filter(Boolean)).toEqual(
    [1, 2, 3, 4, 5, 6, 13, 14, 15, 16].map(String),
  )
})

it("draws the deleted lines at the end of a hunk above the header of the next one", () => {
  const tight = `diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,2 +1 @@
 one
-two
@@ -8,2 +7 @@
 eight
-nine
`
  const { container } = render(
    <DiffEditor file={fileOf(tight)} wrap={false} blocks={[block("old", 2, "below")]} />,
  )
  expect(drawn(container)).toEqual(["@@", "one", "two", "[below old 2]", "@@", "eight", "nine"])
})

it("draws each hunk of deleted lines alone under its own header", () => {
  const bare = `diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -2 +1,0 @@
-two
@@ -8 +6,0 @@
-eight
`
  const { container } = render(<DiffEditor file={fileOf(bare)} wrap={false} />)
  expect(drawn(container)).toEqual(["@@", "two", "@@", "eight"])
})

it("keeps one row for each line that ends in a carriage return", () => {
  const { container } = render(
    <DiffEditor
      file={fileOf(DIFF.replaceAll(/^([ +-](?!-|\+).*)$/gm, "$1\r"))}
      wrap={false}
      blocks={[block("new", 12)]}
    />,
  )
  expect(drawn(container)).toEqual([
    ...["@@", "keep", "gone", "also gone", "added", "[above new 12]", "more"],
  ])
  expect(column(container, "new")).toEqual(["10", "11", "12"])
})

it("marks what changed within the lines of one change", () => {
  const { container } = render(
    <DiffEditor
      file={fileOf(DIFF.replace("-gone", "-let count = 1").replace("+added", "+let count = 2"))}
      wrap={false}
    />,
  )
  const texts = (of: string) => [...container.querySelectorAll(of)].map((each) => each.textContent)
  expect(texts(".cm-deletedText")[0]).toBe("1")
  expect(texts(".cm-changedText")[0]).toBe("2")
  expect(texts(".cm-changedLine")).toEqual(["let count = 2", "more"])
})
