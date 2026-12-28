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
