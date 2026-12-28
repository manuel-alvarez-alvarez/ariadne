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

export interface FileStat {
  additions: number
  deletions: number
  binary: boolean
}

/**
 * The counts of `git diff --stat`, by the name the tree gives each file. The
 * daemon asks git for a graph as wide as the counts, so each `+` and `-` is
 * one line. Git quotes a name with a byte outside ASCII, as `"caf\303\251"`,
 * and the tree names a path by its UTF-8 text, quoted only where it is not
 * UTF-8 or starts with `"`, so each label is read back to its bytes and named
 * as the tree does. A renamed file's label names both paths, as `old => new`
 * or `dir/{old => new}/file`, and is keyed by the new one.
 */
export function parseStat(text: string): Map<string, FileStat> {
  const stats = new Map<string, FileStat>()
  for (const line of text.split("\n")) {
    const found = /^\s*(.+)\s\|\s+(?:(\d+)\s*([+-]*)|Bin\b.*)$/.exec(line)
    if (!found?.[1]) continue
    const graph = found[3] ?? ""
    stats.set(treeName(headPath(labelBytes(found[1].trim()))), {
      additions: graph.replaceAll("-", "").length,
      deletions: graph.replaceAll("+", "").length,
      binary: found[2] === undefined,
    })
  }
  return stats
}

const ESCAPES: Record<string, number> = { a: 7, b: 8, t: 9, n: 10, v: 11, f: 12, r: 13 }

/** The bytes of a label as git prints it: C-quoted between `"`, else its own text. */
function labelBytes(label: string): number[] {
  if (!(label.length >= 2 && label.startsWith('"') && label.endsWith('"'))) {
    return [...new TextEncoder().encode(label)]
  }
  const body = new TextEncoder().encode(label.slice(1, -1))
  const bytes: number[] = []
  for (let at = 0; at < body.length; at++) {
    const byte = body[at] as number
    if (byte !== 0x5c) {
      bytes.push(byte)
      continue
    }
    const next = String.fromCharCode(body[++at] ?? 0)
    if (next >= "0" && next <= "3") {
      const octal = String.fromCharCode(...body.slice(at, at + 3))
      bytes.push(Number.parseInt(octal, 8))
      at += 2
    } else {
      bytes.push(ESCAPES[next] ?? next.charCodeAt(0))
    }
  }
  return bytes
}

/** The new path of a label that names a rename, else the label, as bytes. */
function headPath(bytes: number[]): number[] {
  const name = String.fromCharCode(...bytes)
  const braced = /^(.*)\{.* => (.*)\}(.*)$/.exec(name)
  const joined = braced ? `${braced[1]}${braced[2]}${braced[3]}`.replace("//", "/") : undefined
  const at = name.indexOf(" => ")
  const head = joined ?? (at < 0 ? name : name.slice(at + 4))
  return [...head].map((char) => char.charCodeAt(0))
}

/** The name the tree serves a path by: its UTF-8 text, or git's quoting of it where that is not safe. */
function treeName(bytes: number[]): string {
  if (bytes[0] !== 0x22) {
    try {
      return new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(bytes))
    } catch {
      // Not UTF-8: quoted below.
    }
  }
  let name = '"'
  for (const byte of bytes) {
    if (byte === 0x22 || byte === 0x5c) name += `\\${String.fromCharCode(byte)}`
    else if (byte >= 0x20 && byte <= 0x7e) name += String.fromCharCode(byte)
    else name += `\\${byte.toString(8).padStart(3, "0")}`
  }
  return `${name}"`
}
