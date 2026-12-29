import { describe, expect, it } from "vitest"
import configText from "../../src-tauri/tauri.conf.json?raw"

const config = JSON.parse(configText) as {
  app: {
    windows: Array<{ acceptFirstMouse?: boolean; dragDropEnabled?: boolean }>
    security: { csp: string }
  }
}

describe("Tauri window configuration", () => {
  it("lets the first click operate a control on an inactive window", () => {
    expect(config.app.windows).toHaveLength(1)
    expect(config.app.windows[0]?.acceptFirstMouse).toBe(true)
  })

  it("lets the webview take a dropped file, which the shell would else keep", () => {
    expect(config.app.windows[0]?.dragDropEnabled).toBe(false)
  })

  it("carries a restrictive content security policy", () => {
    const { csp } = config.app.security

    expect(csp).toContain("script-src 'self'")
    expect(csp).toContain("object-src 'none'")
    expect(csp).toContain("base-uri 'none'")
    expect(csp).toContain("frame-ancestors 'none'")
    expect(csp).toContain("connect-src 'self' http: https: ws: wss: ipc: http://ipc.localhost")
    expect(csp).toContain("frame-src 'self'")
    expect(csp).not.toContain("unsafe-eval")
  })

  it("lets images load from the app, proxied blobs, and the ACP registry CDN alone", () => {
    const imgSrc = config.app.security.csp
      .split(";")
      .map((directive) => directive.trim())
      .find((directive) => directive.startsWith("img-src"))

    expect(imgSrc).toBe("img-src 'self' blob: https://cdn.agentclientprotocol.com")
  })
})
