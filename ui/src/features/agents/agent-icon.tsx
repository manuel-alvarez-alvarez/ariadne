/**
 * The icon of one coding agent.
 *
 * Three sources, in order: the SVG bundled for the agents Ariadne knows by
 * id, the `icon` URL the daemon reports for it, and the first letter of the
 * id. An image that fails to load hands over to the next source, so an
 * offline machine or a dead URL ends at the letter rather than a
 * broken-image box.
 *
 * The webview's `img-src` allows `'self'`, in-app `blob:` URLs, and the ACP
 * registry CDN alone, so untrusted Markdown cannot load remote hosts.
 * Bundled SVGs sit under `public/` and load from `'self'`; ACP registry CDN
 * URLs load directly; any other HTTP(S) icon URL configured on an agent is
 * fetched through the daemon's controlled `GET /v1/acp-agents/{id}/icon`
 * proxy and rendered as a revoked-on-unmount `blob:` URL.
 */

import { useEffect, useState } from "react"

import { type Host, hostBaseUrl, LOCAL_HOST } from "@/api"
import { cn } from "@/lib/format"

const REGISTRY_CDN_ORIGIN = "https://cdn.agentclientprotocol.com"

/** Registry agent id → the SVG bundled for it. */
const BUNDLED: Record<string, string> = {
  "claude-acp": "/agent-icons/claude.svg",
  "codex-acp": "/agent-icons/codex.svg",
  opencode: "/agent-icons/opencode.svg",
  "opencode-v2": "/agent-icons/opencode.svg",
  gemini: "/agent-icons/gemini.svg",
  "antigravity-acp": "/agent-icons/antigravity.svg",
}

/** Whether `url` is allowed directly by the shipped `img-src` policy. */
function isDirectImageUrl(url: string): boolean {
  if (url.startsWith("/")) return true
  try {
    return new URL(url).origin === REGISTRY_CDN_ORIGIN
  } catch {
    return false
  }
}

/** Whether `url` uses HTTP or HTTPS and can be proxied through the daemon. */
function isHttpUrl(url: string): boolean {
  try {
    const { protocol } = new URL(url)
    return protocol === "http:" || protocol === "https:"
  } catch {
    return false
  }
}

export function AgentIcon({
  agentId,
  icon,
  host = LOCAL_HOST,
  className,
  size = 16,
  label,
}: {
  agentId: string
  /** The agent's icon URL, where the daemon has one. */
  icon?: string | null
  /** The host whose daemon proxies external icon URLs (default: `local`). */
  host?: Host
  className?: string
  /** Side of the square, in pixels. */
  size?: number
  /** The accessible name. Without one the icon is decorative. */
  label?: string
}) {
  // Track failed candidate URLs so a broken bundled image falls back to the
  // configured/registry icon, and a broken icon falls back to the letter.
  const [failed, setFailed] = useState<string[]>([])
  const [proxied, setProxied] = useState<{ key: string; url: string } | null>(null)

  const trimmedIcon = icon?.trim() || undefined
  const bundled = BUNDLED[agentId]
  const activeCandidate =
    [bundled, trimmedIcon].find((url) => url && !failed.includes(url)) || undefined
  const needsProxy =
    activeCandidate !== undefined &&
    activeCandidate === trimmedIcon &&
    !isDirectImageUrl(activeCandidate) &&
    isHttpUrl(activeCandidate)
  const proxyKey = needsProxy ? `${host}\0${agentId}\0${activeCandidate}` : null

  useEffect(() => {
    if (!proxyKey || !activeCandidate) return
    const baseUrl = hostBaseUrl(host)
    if (!baseUrl) {
      setFailed((urls) => (urls.includes(activeCandidate) ? urls : [...urls, activeCandidate]))
      return
    }
    const controller = new AbortController()
    let objectUrl: string | undefined
    const endpoint = `${baseUrl}/v1/acp-agents/${encodeURIComponent(agentId)}/icon`
    void fetch(endpoint, { signal: controller.signal })
      .then(async (response) => {
        if (!response.ok) throw new Error(`HTTP ${response.status}`)
        const blob = await response.blob()
        if (!blob.type.startsWith("image/") || blob.size === 0) {
          throw new Error("non-image icon response")
        }
        if (controller.signal.aborted) return
        objectUrl = URL.createObjectURL(blob)
        setProxied({ key: proxyKey, url: objectUrl })
      })
      .catch(() => {
        if (controller.signal.aborted) return
        setFailed((urls) => (urls.includes(activeCandidate) ? urls : [...urls, activeCandidate]))
      })
    return () => {
      controller.abort()
      if (objectUrl) URL.revokeObjectURL(objectUrl)
    }
  }, [activeCandidate, agentId, host, proxyKey])

  let src: string | undefined
  if (activeCandidate) {
    if (isDirectImageUrl(activeCandidate)) {
      src = activeCandidate
    } else if (proxyKey && proxied?.key === proxyKey) {
      src = proxied.url
    }
  }
  const a11y = label ? { role: "img", "aria-label": label } : { "aria-hidden": true as const }

  if (src && activeCandidate) {
    return (
      <img
        src={src}
        alt={label ?? ""}
        width={size}
        height={size}
        onError={() =>
          setFailed((urls) => (urls.includes(activeCandidate) ? urls : [...urls, activeCandidate]))
        }
        className={cn("shrink-0 object-contain", className)}
        {...(label ? {} : { "aria-hidden": true })}
      />
    )
  }
  return (
    <span
      {...a11y}
      style={{ width: size, height: size, fontSize: Math.max(8, Math.round(size * 0.6)) }}
      className={cn(
        "inline-flex shrink-0 items-center justify-center rounded-sm bg-muted font-medium text-muted-foreground uppercase leading-none",
        className,
      )}
    >
      {agentId.charAt(0)}
    </span>
  )
}
