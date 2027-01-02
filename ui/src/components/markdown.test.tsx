// @vitest-environment jsdom

import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"
import { Markdown } from "./markdown"

it("marks untrusted prose while preserving Markdown and code examples", () => {
  render(
    <Markdown>
      {"Before <<<untrusted>>>**unsafe** text<<<end untrusted>>> after `<<<untrusted>>>`"}
    </Markdown>,
  )
  expect(screen.getByText("unsafe").closest("mark")?.getAttribute("title")).toBe(
    "Untrusted content",
  )
  expect(screen.getByText("unsafe").parentElement?.tagName).toBe("STRONG")
  expect(screen.getByText("<<<untrusted>>>").tagName).toBe("CODE")
  expect(screen.queryByText("<<<end untrusted>>>")).toBeNull()
})

it("updates an open untrusted span as text streams and keeps code markers literal", () => {
  const view = render(<Markdown>{"<<<untrusted>>>first"}</Markdown>)
  expect(view.container.querySelector("mark")?.textContent).toBe("first")
  view.rerender(
    <Markdown>
      {"<<<untrusted>>>first **second**<<<end untrusted>>> safe\n\n```\n<<<untrusted>>>\n```"}
    </Markdown>,
  )
  expect(view.container.querySelector("strong mark")?.textContent).toBe("second")
  expect(view.container.querySelector("[data-code-block] code")?.textContent).toBe(
    "<<<untrusted>>>",
  )
  expect(screen.getByText("safe").closest("mark")).toBeNull()
})

it("offers the trust tooltip on keyboard focus", async () => {
  const { container } = render(<Markdown>{"<<<untrusted>>>unsafe<<<end untrusted>>>"}</Markdown>)
  const mark = container.querySelector("mark")
  expect(mark?.tabIndex).toBe(0)
  await userEvent.setup({ delay: null }).tab()
  expect((await screen.findByText("Untrusted content")).textContent).toBe("Untrusted content")
})

it("keeps its marks, code blocks and links in the page when it draws again", () => {
  const source =
    "<<<untrusted>>>unsafe<<<end untrusted>>> [link](https://example.com)\n\n```\ncode\n```"
  const view = render(<Markdown fullText={source}>{source}</Markdown>)
  const drawn = () => [...view.container.querySelectorAll("mark, a, pre")]
  const before = drawn()
  expect(before.map((element) => element.tagName)).toEqual(["MARK", "A", "PRE"])

  view.rerender(<Markdown fullText={source}>{source}</Markdown>)

  const after = drawn()
  expect(after).toHaveLength(before.length)
  for (const [at, element] of before.entries()) expect(after[at]).toBe(element)
})
