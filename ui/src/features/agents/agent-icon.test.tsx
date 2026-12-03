// @vitest-environment jsdom

/**
 * The icon of one agent: which source it draws from, and what it falls back
 * to. The bundled SVG wins over the registry URL, and a URL that fails to
 * load leaves the first letter of the id rather than a broken image.
 */

import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { daemonFetch } from "@/test/setup"
import { AgentIcon } from "./agent-icon"

const CDN = "https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg"
const EXTERNAL = "https://example.com/my-agent.svg"
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"></svg>'

describe("AgentIcon", () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it("draws the bundled SVG of an agent that has one, over the registry URL", () => {
    render(<AgentIcon agentId="codex-acp" icon={CDN} label="Codex" />)

    expect(screen.getByRole("img", { name: "Codex" }).getAttribute("src")).toBe(
      "/agent-icons/codex.svg",
    )
  })

  it("bundles an icon for Claude, both opencode ids, Gemini and Antigravity", () => {
    for (const id of ["claude-acp", "opencode", "opencode-v2", "gemini", "antigravity-acp"]) {
      const { container, unmount } = render(<AgentIcon agentId={id} />)
      expect(container.querySelector("img")?.getAttribute("src")).toMatch(/^\/agent-icons\//)
      unmount()
    }
  })

  it("draws the registry URL of an agent with nothing bundled", () => {
    render(<AgentIcon agentId="goose" icon={CDN} label="Goose" />)

    expect(screen.getByRole("img", { name: "Goose" }).getAttribute("src")).toBe(CDN)
  })

  it("loads external configured icons through the daemon proxy as a blob URL and revokes on unmount", async () => {
    const createUrl = vi.fn(() => "blob:http://localhost/custom-icon")
    const revokeUrl = vi.fn()
    const origCreate = URL.createObjectURL
    const origRevoke = URL.revokeObjectURL
    URL.createObjectURL = createUrl
    URL.revokeObjectURL = revokeUrl
    try {
      daemonFetch.mockResolvedValue(
        new Response(SVG, {
          status: 200,
          headers: { "content-type": "image/svg+xml" },
        }),
      )

      const { unmount } = render(<AgentIcon agentId="my-agent" icon={EXTERNAL} label="My Agent" />)

      await waitFor(() => {
        expect(screen.getByRole("img", { name: "My Agent" }).getAttribute("src")).toBe(
          "blob:http://localhost/custom-icon",
        )
      })
      expect(daemonFetch).toHaveBeenCalledWith(
        "http://127.0.0.1:7676/v1/acp-agents/my-agent/icon",
        expect.objectContaining({ signal: expect.any(AbortSignal) }),
      )

      unmount()
      expect(revokeUrl).toHaveBeenCalledWith("blob:http://localhost/custom-icon")
    } finally {
      URL.createObjectURL = origCreate
      URL.revokeObjectURL = origRevoke
    }
  })

  it("falls back to the first letter when the daemon proxy rejects an external icon", async () => {
    daemonFetch.mockResolvedValue(new Response("bad gateway", { status: 502 }))

    render(<AgentIcon agentId="my-agent" icon={EXTERNAL} label="My Agent" />)

    await waitFor(() => {
      expect(daemonFetch).toHaveBeenCalled()
    })
    expect(screen.getByRole("img", { name: "My Agent" }).textContent).toBe("m")
    expect(document.querySelector("img")).toBeNull()
  })

  it("ignores non-HTTP schemes and falls back to the first letter without fetching", () => {
    render(<AgentIcon agentId="my-agent" icon="javascript:alert(1)" label="My Agent" />)

    expect(screen.getByRole("img", { name: "My Agent" }).textContent).toBe("m")
    expect(document.querySelector("img")).toBeNull()
    expect(daemonFetch).not.toHaveBeenCalled()
  })

  it("falls back to the first letter where there is no icon", () => {
    render(<AgentIcon agentId="goose" icon={null} />)

    expect(screen.getByText("g")).toBeTruthy()
  })

  it("falls back to the first letter when the image fails to load", () => {
    render(<AgentIcon agentId="goose" icon={CDN} label="Goose" />)

    fireEvent.error(screen.getByRole("img", { name: "Goose" }))

    expect(screen.getByRole("img", { name: "Goose" }).textContent).toBe("g")
    expect(document.querySelector("img")).toBeNull()
  })

  it("tries the registry URL when the bundled image fails, then the letter when it fails too", () => {
    render(<AgentIcon agentId="codex-acp" icon={CDN} label="Codex" />)

    fireEvent.error(screen.getByRole("img", { name: "Codex" }))
    expect(screen.getByRole("img", { name: "Codex" }).getAttribute("src")).toBe(CDN)

    fireEvent.error(screen.getByRole("img", { name: "Codex" }))
    expect(screen.getByRole("img", { name: "Codex" }).textContent).toBe("c")
    expect(document.querySelector("img")).toBeNull()
  })

  it("is decorative without a label, and sized as asked", () => {
    const { container } = render(<AgentIcon agentId="goose" size={32} />)

    const mark = container.firstElementChild as HTMLElement
    expect(mark.getAttribute("aria-hidden")).toBe("true")
    expect(mark.style.width).toBe("32px")
  })
})
