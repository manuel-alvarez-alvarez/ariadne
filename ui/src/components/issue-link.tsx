import { FACT_LINK } from "@/components/fact-list"

/** A link to the issue that a goal or a task came from, as a fact of its panel. */
export function IssueLink({ url }: { url: string }) {
  return (
    <a href={url} target="_blank" rel="noreferrer" title={url} className={FACT_LINK}>
      {issueText(url)}
    </a>
  )
}

/** The short text of a forge's issue link: `#12`, or `Issue` where the URL names no number. */
function issueText(url: string): string {
  const number = /\/issues\/(\d+)(?:[/?#]|$)/.exec(url)?.[1]
  return number ? `#${number}` : "Issue"
}
