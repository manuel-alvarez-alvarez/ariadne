/**
 * Markdown as the agents write it: goal and task descriptions, review bodies
 * and profile prompts — one renderer, so the same prose reads the same
 * wherever it is shown.
 *
 * No typography plugin is installed, so the element styles are spelled out
 * here, as variants on the wrapper rather than as element overrides: the list
 * then covers every element `remark-gfm` can produce, not only the ones that
 * were thought of.
 */

import { Children, createContext, isValidElement, type ReactNode, useContext } from "react"
import ReactMarkdown, { type Components } from "react-markdown"
import remarkGfm from "remark-gfm"
import remarkParse from "remark-parse"
import { unified } from "unified"

import { CodeBlock } from "@/components/code-block"
import { UntrustedMark } from "@/components/untrusted-mark"
import { cn } from "@/lib/format"

const PROSE = [
  "text-sm leading-relaxed break-words",
  "[&>*+*]:mt-3",
  // Agents write prose with meaningful line breaks inside a paragraph.
  "[&_p]:whitespace-pre-wrap",
  "[&_h1]:font-heading [&_h1]:text-xl [&_h1]:leading-snug [&_h1]:font-semibold",
  "[&_h2]:font-heading [&_h2]:text-lg [&_h2]:leading-snug [&_h2]:font-semibold",
  "[&_h3]:font-heading [&_h3]:text-base [&_h3]:leading-snug [&_h3]:font-medium",
  "[&_h4]:font-heading [&_h4]:text-sm [&_h4]:leading-snug [&_h4]:font-medium",
  // A nested list keeps its own indent; a task list drops its bullets, not its indent.
  "[&_ul]:list-disc [&_ul]:pl-5 [&_ol]:list-decimal [&_ol]:pl-5 [&_li]:my-0.5",
  "[&_ul.contains-task-list]:list-none [&_li.task-list-item_input]:mr-1.5 [&_li.task-list-item_input]:align-middle",
  "[&_del]:text-muted-foreground [&_del]:line-through",
  "[&_kbd]:rounded [&_kbd]:border [&_kbd]:bg-muted [&_kbd]:px-1 [&_kbd]:py-0.5 [&_kbd]:font-mono [&_kbd]:text-xs",
  "[&_a]:text-primary [&_a]:underline [&_a]:underline-offset-3",
  "[&_code]:rounded [&_code]:bg-muted [&_code]:px-1 [&_code]:py-0.5 [&_code]:font-mono [&_code]:text-xs",
  "[&_pre_code]:bg-transparent [&_pre_code]:p-0",
  "[&_blockquote]:border-l-2 [&_blockquote]:pl-3 [&_blockquote]:text-muted-foreground",
  "[&_hr]:my-4 [&_hr]:border-t",
  "[&_table]:w-full [&_table]:border-collapse [&_table]:text-left",
  "[&_th]:border-b [&_th]:py-1 [&_th]:pr-3 [&_th]:font-medium [&_th]:[overflow-wrap:break-word]",
  "[&_td]:border-b [&_td]:py-1 [&_td]:pr-3 [&_td]:align-top [&_td]:[overflow-wrap:anywhere]",
  "[&_img]:max-w-full",
].join(" ")

type Node = {
  type: string
  value?: string
  children?: Node[]
  data?: { hName: string; hProperties?: Record<string, unknown> }
}

/**
 * Raw HTML stays off, but a person writes `<kbd>Ctrl</kbd>` for a key: the
 * parser hands that over as an html node, the text, and a closing html node,
 * and this turns each such run into a `kbd` element.
 */
function remarkKbd() {
  const walk = (node: Node) => {
    const kids = node.children
    if (!kids) return
    for (let open = 0; open < kids.length; open += 1) {
      if (kids[open]?.type !== "html" || kids[open]?.value?.toLowerCase() !== "<kbd>") continue
      const close = kids.findIndex(
        (kid, at) => at > open && kid.type === "html" && kid.value?.toLowerCase() === "</kbd>",
      )
      if (close < 0) continue
      const inside = kids.slice(open + 1, close)
      kids.splice(open, close - open + 1, {
        type: "kbd",
        data: { hName: "kbd" },
        children: inside,
      })
    }
    kids.forEach(walk)
  }
  return walk
}

function remarkUntrusted() {
  let untrusted = false
  const normalize = (node: Node) => {
    const kids = node.children
    if (!kids) return
    for (let i = 1; i < kids.length - 1; i += 1) {
      const kid = kids[i]
      const before = kids[i - 1]
      const after = kids[i + 1]
      if (
        kid &&
        before &&
        after &&
        kid.type === "html" &&
        (kid.value === "<untrusted>" || kid.value === "<end untrusted>") &&
        before.type === "text" &&
        before.value?.endsWith("<<") &&
        after.type === "text" &&
        after.value?.startsWith(">>")
      ) {
        before.value = before.value.slice(0, -2)
        after.value = after.value.slice(2)
        kid.type = kid.value === "<untrusted>" ? "trustOpen" : "trustClose"
      }
    }
    kids.forEach(normalize)
  }
  const walk = (node: Node) => {
    if (!node.children) return
    node.children = node.children.flatMap((kid) => {
      if (kid.type === "trustOpen" || kid.type === "trustClose") {
        untrusted = kid.type === "trustOpen"
        return []
      }
      if (kid.type === "text" && untrusted && kid.value) {
        return [
          {
            type: "untrusted",
            data: {
              hName: "mark",
              hProperties: { title: "Untrusted content", tabIndex: 0, className: ["untrusted"] },
            },
            children: [kid],
          },
        ]
      }
      // Code inside untrusted prose keeps the highlight; its own text stays literal.
      if (untrusted && (kid.type === "code" || kid.type === "inlineCode")) {
        return [
          {
            type: "untrusted",
            data: {
              hName: "mark",
              hProperties: {
                title: "Untrusted content",
                tabIndex: 0,
                className: kid.type === "code" ? ["untrusted", "untrusted-block"] : ["untrusted"],
              },
            },
            children: [kid],
          },
        ]
      }
      if (kid.type !== "code" && kid.type !== "inlineCode") walk(kid)
      return [kid]
    })
  }
  return (tree: Node) => {
    normalize(tree)
    walk(tree)
  }
}

/** The files a `path:line` in the prose can name, and what opens one. */
interface References {
  known: (path: string) => boolean
  open: (path: string, start: number, end: number) => void
}

/** `path:line`, or `path:first-last`, of a file `known` knows. */
function reference(text: string, known: References["known"], node: Node): Node | undefined {
  const [, path, start, end] = /^(.+?):(\d+)(?:-(\d+))?$/.exec(text) ?? []
  if (path === undefined || start === undefined || !known(path)) return undefined
  return {
    type: "reference",
    data: {
      hName: "button",
      hProperties: { dataPath: path, dataStart: start, dataEnd: end ?? start },
    },
    children: [node],
  }
}

/** A run of prose, with each reference inside it as a node of its own. */
function splitReferences(node: Node, known: References["known"]): Node[] {
  const value = node.value ?? ""
  const parts: Node[] = []
  let done = 0
  for (const match of value.matchAll(/(?<!\S)\S+?:\d+(?:-\d+)?(?!\w)/g)) {
    // The bracket or quote a reference is written inside is not of its path.
    let skip = 0
    let found: Node | undefined
    for (;;) {
      const text = match[0].slice(skip)
      found = reference(text, known, { type: "text", value: text })
      if (found || !/^[([{"'*]/.test(text)) break
      skip += 1
    }
    if (!found) continue
    const at = match.index + skip
    if (at > done) parts.push({ type: "text", value: value.slice(done, at) })
    parts.push(found)
    done = match.index + match[0].length
  }
  if (done === 0) return [node]
  if (done < value.length) parts.push({ type: "text", value: value.slice(done) })
  return parts
}

function remarkReferences(known: References["known"]) {
  const walk = (node: Node) => {
    if (!node.children) return
    node.children = node.children.flatMap((kid) => {
      // A link keeps its own target.
      if (kid.type === "link" || kid.type === "linkReference") return [kid]
      if (kid.type === "inlineCode") return [reference(kid.value ?? "", known, kid) ?? kid]
      if (kid.type === "text") return splitReferences(kid, known)
      walk(kid)
      return [kid]
    })
  }
  return () => walk
}

/** The text of a fenced block's `code` child, and the language its fence names. */
function fence(children: ReactNode): { code: string; language: string | undefined } | undefined {
  const child = Children.toArray(children)[0]
  if (!isValidElement<{ className?: string; children?: ReactNode }>(child)) return undefined
  const code = Children.toArray(child.props.children).join("").replace(/\n$/, "")
  return { code, language: /language-([\w+#-]+)/.exec(child.props.className ?? "")?.[1] }
}

/** What the elements of one text need from it: where a reference goes, and what each fence copies. */
const SourceContext = createContext<{
  references: References | undefined
  /** The whole code of each fenced block, by its offset in the source. */
  copies: ReadonlyMap<number, string>
}>({ references: undefined, copies: new Map() })

/**
 * The elements drawn by components of the app. They are made once: a new function
 * on each render is a new component to React, which then rebuilds each mark, link
 * and block. That drops the reader's selection in them, and the rows that go
 * for a moment move a transcript that scrolls.
 */
const COMPONENTS: Components = {
  // Only a reference is a button: raw HTML stays off, and GFM draws none.
  button: function Reference({ children: content, node }) {
    const { references } = useContext(SourceContext)
    return (
      <button
        type="button"
        className="cursor-pointer text-primary underline underline-offset-3"
        onClick={() =>
          references?.open(
            String(node?.properties.dataPath),
            Number(node?.properties.dataStart),
            Number(node?.properties.dataEnd),
          )
        }
      >
        {content}
      </button>
    )
  },
  mark: ({ children: content, className }) => (
    <UntrustedMark block={className?.includes("untrusted-block")}>{content}</UntrustedMark>
  ),
  // A fenced block is code: highlighted where the language is known,
  // with its Copy control, and never a scroll area of its own.
  pre: function Fence({ children: content, node }) {
    const { copies } = useContext(SourceContext)
    const block = fence(content)
    return block ? (
      <CodeBlock
        code={block.code}
        copy={copies.get(node?.position?.start.offset ?? -1) ?? block.code}
        language={block.language}
      />
    ) : (
      <pre className="whitespace-pre-wrap break-words">{content}</pre>
    )
  },
  // Anything an agent links to is outside the app; keep the webview on
  // the app and hand the URL to the browser instead.
  a: ({ children: content, ...props }) => (
    <a {...props} target="_blank" rel="noreferrer noopener">
      {content}
    </a>
  ),
}

export function Markdown({
  children,
  className,
  fullText,
  references,
}: {
  children: string
  className?: string
  /** The source before folding, used to copy complete code blocks. */
  fullText?: string
  /** Makes each inline `path:line` of a known file open it. */
  references?: References
}) {
  const copies = new Map<number, string>()
  if (fullText !== undefined) {
    const tree = unified().use(remarkParse).use(remarkGfm).parse(fullText)
    const visit = (node: typeof tree | (typeof tree.children)[number]) => {
      if (node.type === "code" && node.position?.start.offset !== undefined)
        copies.set(node.position.start.offset, node.value)
      if ("children" in node) node.children.forEach(visit)
    }
    visit(tree)
  }
  return (
    <div className={cn(PROSE, className)}>
      <SourceContext value={{ references, copies }}>
        <ReactMarkdown
          remarkPlugins={[
            remarkGfm,
            remarkKbd,
            remarkUntrusted,
            ...(references ? [remarkReferences(references.known)] : []),
          ]}
          components={COMPONENTS}
        >
          {children}
        </ReactMarkdown>
      </SourceContext>
    </div>
  )
}
