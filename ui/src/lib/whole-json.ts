/**
 * The indented form of a text that parses whole as JSON, a scalar included,
 * else `undefined`. Text with an untrusted marker is never JSON here: it
 * draws as Markdown, which keeps the highlight (spec 015 rule 114).
 */
export function wholeJson(text: string): string | undefined {
  const trimmed = text.trim()
  if (trimmed === "" || trimmed.includes("<<<untrusted>>>")) return undefined
  try {
    return JSON.stringify(JSON.parse(trimmed), null, 2)
  } catch {
    return undefined
  }
}
