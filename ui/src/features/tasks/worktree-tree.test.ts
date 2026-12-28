import { expect, it } from "vitest"

import { parseStat } from "./worktree-tree"

it("reads the counts of each file, one line to each + and -", () => {
  const stats = parseStat(
    [
      " src/a.ts | 5 ++---",
      " dir with space/b.md | 1 +",
      " docs/old.md | 2 --",
      " 3 files changed, 3 insertions(+), 5 deletions(-)",
      "",
    ].join("\n"),
  )

  expect(stats.get("src/a.ts")).toEqual({ additions: 2, deletions: 3, binary: false })
  expect(stats.get("dir with space/b.md")).toEqual({ additions: 1, deletions: 0, binary: false })
  expect(stats.get("docs/old.md")).toEqual({ additions: 0, deletions: 2, binary: false })
  expect(stats.size).toBe(3)
})

it("keys a renamed file by its new path, in both forms git prints", () => {
  const stats = parseStat(
    " old.ts => new.ts | 2 +-\n src/{a => b}/c.ts | 1 +\n src/{ => lib}/d.ts | 1 +\n",
  )

  expect([...stats.keys()]).toEqual(["new.ts", "src/b/c.ts", "src/lib/d.ts"])
})

it("marks a binary file", () => {
  expect(parseStat(" img.png | Bin 0 -> 12 bytes\n").get("img.png")?.binary).toBe(true)
})

it("names a file git quotes for its UTF-8 characters by the text the tree gives it", () => {
  const stats = parseStat(
    ' "caf\\303\\251.txt" | 2 +-\n "dir/\\346\\227\\245\\346\\234\\254.md" | 1 +\n',
  )

  expect(stats.get("café.txt")).toEqual({ additions: 1, deletions: 1, binary: false })
  expect(stats.get("dir/日本.md")).toEqual({ additions: 1, deletions: 0, binary: false })
})

it("names a file that is not UTF-8 or starts with a quote as the tree quotes it", () => {
  const stats = parseStat(' "caf\\351.txt" | 1 +\n "\\"quoted.txt" | 2 ++\n "tab\\there" | 1 -\n')

  expect(stats.get('"caf\\351.txt"')).toEqual({ additions: 1, deletions: 0, binary: false })
  expect(stats.get('"\\"quoted.txt"')).toEqual({ additions: 2, deletions: 0, binary: false })
  expect(stats.get('"tab\\011here"')).toBeUndefined()
  expect(stats.get("tab\there")).toEqual({ additions: 0, deletions: 1, binary: false })
})

it("names a renamed file by its new path, as git prints a rename that needs quoting", () => {
  // The lines of `git diff --stat=100000,100000` for three renames of UTF-8 names.
  const stats = parseStat(
    [
      ' "caf\\303\\251/a.txt" => "caf\\303\\251/b.txt" | 1 +',
      ' dir/old.txt => "dir/caf\\303\\251.txt"       | 1 +',
      ' old.txt => "r\\303\\251sum\\303\\251.txt"      | 1 +',
      " 3 files changed, 3 insertions(+)",
      "",
    ].join("\n"),
  )

  expect([...stats.keys()]).toEqual(["café/b.txt", "dir/café.txt", "résumé.txt"])
  for (const stat of stats.values()) {
    expect(stat).toEqual({ additions: 1, deletions: 0, binary: false })
  }
})
