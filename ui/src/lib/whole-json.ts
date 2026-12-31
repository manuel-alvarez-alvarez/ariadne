/**
 * The indented form of a text that parses whole as JSON, a scalar included,
 * else `undefined`. Text with an untrusted marker is never JSON here: it
 * draws as Markdown, which keeps the highlight (desktop-app, "Highlight of untrusted prose").
 *
 * The text is re-indented token by token, never parsed into values, so a
 * number such as a 64-bit id or `1e400` keeps its source digits.
 */
export function wholeJson(text: string): string | undefined {
  const trimmed = text.trim()
  if (trimmed === "" || trimmed.includes("<<<untrusted>>>")) return undefined
  try {
    JSON.parse(trimmed)
  } catch {
    return undefined
  }
  return indent(trimmed)
}

const TOKEN = /"(?:[^"\\]|\\.)*"|[{}[\],:]|[^\s{}[\],:"]+/gy

function indent(json: string): string {
  let out = ""
  let depth = 0
  const pad = () => "\n" + "  ".repeat(depth)
  const tokens = json.match(new RegExp(TOKEN.source, "g")) ?? []
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i]
    if (token === "{" || token === "[") {
      const close = token === "{" ? "}" : "]"
      if (tokens[i + 1] === close) {
        out += token + close
        i++
      } else {
        depth++
        out += token + pad()
      }
    } else if (token === "}" || token === "]") {
      depth--
      out += pad() + token
    } else if (token === ",") {
      out += "," + pad()
    } else if (token === ":") {
      out += ": "
    } else {
      out += token
    }
  }
  return out
}
