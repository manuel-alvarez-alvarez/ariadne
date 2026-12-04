/**
 * Real-browser proof for configured external agent icons under the shipped
 * Tauri `img-src` policy (`ui/src-tauri/tauri.conf.json`).
 *
 * The test applies the shipped `img-src` directive to the document, proves
 * that an unproxied external `<img>` still triggers a `securitypolicyviolation`,
 * and proves that `AgentIcon` renders an externally hosted configured icon
 * through the daemon proxy (`GET /v1/acp-agents/{id}/icon`) as a `blob:` URL
 * with zero policy violations in both Chromium and WebKit.
 */

import { render, screen } from "@testing-library/react"
import { beforeAll, describe, expect, it } from "vitest"

import { daemonFetch } from "@/test/browser-setup"
import configText from "../../../src-tauri/tauri.conf.json?raw"
import { AgentIcon } from "./agent-icon"

const EXTERNAL = "https://example.com/my-agent.svg"
const SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="#4285f4"/></svg>'

const tauriConfig = JSON.parse(configText) as {
  app: { security: { csp: string } }
}

const shippedImgSrc = tauriConfig.app.security.csp
  .split(";")
  .map((directive) => directive.trim())
  .find((directive) => directive.startsWith("img-src"))

beforeAll(() => {
  if (!shippedImgSrc) throw new Error("missing img-src in tauri.conf.json")
  const meta = document.createElement("meta")
  meta.httpEquiv = "Content-Security-Policy"
  meta.content = shippedImgSrc
  document.head.appendChild(meta)
})

describe("AgentIcon under the shipped desktop CSP", () => {
  it("still blocks direct external image loads under the shipped img-src policy", async () => {
    const violations: string[] = []
    const onViolation = (event: SecurityPolicyViolationEvent) => {
      violations.push(`${event.effectiveDirective}:${event.blockedURI}`)
    }
    document.addEventListener("securitypolicyviolation", onViolation)
    try {
      const img = document.createElement("img")
      img.src = EXTERNAL
      document.body.appendChild(img)
      try {
        await expect.poll(() => violations.some((entry) => entry.startsWith("img-src:"))).toBe(true)
      } finally {
        img.remove()
      }
    } finally {
      document.removeEventListener("securitypolicyviolation", onViolation)
    }
  })

  it("loads a configured external icon through the daemon proxy with no CSP violation", async () => {
    const violations: string[] = []
    const onViolation = (event: SecurityPolicyViolationEvent) => {
      violations.push(`${event.effectiveDirective}:${event.blockedURI}`)
    }
    document.addEventListener("securitypolicyviolation", onViolation)
    daemonFetch.mockResolvedValue(
      new Response(SVG, {
        status: 200,
        headers: { "content-type": "image/svg+xml" },
      }),
    )

    try {
      render(<AgentIcon agentId="custom-agent" icon={EXTERNAL} label="Custom Agent" />)

      await expect
        .poll(() => {
          const el = screen.queryByRole("img", { name: "Custom Agent" })
          if (!(el instanceof HTMLImageElement)) return false
          return el.src.startsWith("blob:") && el.complete && el.naturalWidth > 0
        })
        .toBe(true)

      expect(daemonFetch).toHaveBeenCalledWith(
        "http://127.0.0.1:7676/v1/acp-agents/custom-agent/icon",
        expect.objectContaining({ signal: expect.any(AbortSignal) }),
      )
      expect(violations).toEqual([])
    } finally {
      document.removeEventListener("securitypolicyviolation", onViolation)
    }
  })

  it("falls back to the first letter when the daemon proxy fails, with no CSP violation", async () => {
    const violations: string[] = []
    const onViolation = (event: SecurityPolicyViolationEvent) => {
      violations.push(`${event.effectiveDirective}:${event.blockedURI}`)
    }
    document.addEventListener("securitypolicyviolation", onViolation)
    daemonFetch.mockResolvedValue(new Response("upstream failed", { status: 502 }))

    try {
      render(<AgentIcon agentId="custom-agent" icon={EXTERNAL} label="Custom Agent" />)

      await expect.poll(() => daemonFetch.mock.calls.length).toBeGreaterThan(0)
      expect(screen.getByRole("img", { name: "Custom Agent" }).textContent).toBe("c")
      expect(document.querySelector("img")).toBeNull()
      expect(violations).toEqual([])
    } finally {
      document.removeEventListener("securitypolicyviolation", onViolation)
    }
  })
})
