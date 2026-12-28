/**
 * The flat entries of `GET …/tree` folded by directory: the shape the browser's
 * tree pane draws.
 */

import type { TreeEntryDto } from "@/api"

export type TreeNode = TreeDir | TreeFile

interface TreeDir {
  type: "dir"
  name: string
  /** The directory's path, with no trailing slash. */
  path: string
  children: TreeNode[]
  /** How many changed files lie under it, at any depth. */
  changed: number
}

interface TreeFile {
  type: "file"
  name: string
  entry: TreeEntryDto
}

/** Directories first, then files, each by name. */
export function foldTree(entries: TreeEntryDto[]): TreeNode[] {
  const root: TreeDir = { type: "dir", name: "", path: "", children: [], changed: 0 }
  for (const entry of entries) {
    const parts = entry.path.split("/")
    let dir = root
    for (const [index, name] of parts.slice(0, -1).entries()) {
      const path = parts.slice(0, index + 1).join("/")
      let next = dir.children.find(
        (child): child is TreeDir => child.type === "dir" && child.path === path,
      )
      if (!next) {
        next = { type: "dir", name, path, children: [], changed: 0 }
        dir.children.push(next)
      }
      if (entry.change) next.changed += 1
      dir = next
    }
    dir.children.push({ type: "file", name: parts.at(-1) ?? entry.path, entry })
  }
  sortChildren(root)
  return root.children
}

function sortChildren(dir: TreeDir) {
  dir.children.sort((a, b) =>
    a.type === b.type ? a.name.localeCompare(b.name) : a.type === "dir" ? -1 : 1,
  )
  for (const child of dir.children) if (child.type === "dir") sortChildren(child)
}

/** The files of a folded tree, in the order the pane draws them. */
export function treeFiles(nodes: TreeNode[]): TreeEntryDto[] {
  return nodes.flatMap((node) => (node.type === "dir" ? treeFiles(node.children) : [node.entry]))
}
