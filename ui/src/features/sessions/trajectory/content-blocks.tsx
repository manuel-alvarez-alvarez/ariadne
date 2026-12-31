/**
 * The content blocks of a message or of a call that are not text. An image
 * shows inline. An audio block, a resource and a resource link show as a
 * labelled row with a link. A block with bytes carries a `blob` path of the
 * daemon (trajectory), which the host's address makes whole. The packaged app's
 * policy loads no image from there, so it reads the bytes into a `blob:` URL.
 */

import { isTauri } from "@tauri-apps/api/core"
import { FileAudioIcon, FileIcon, LinkIcon } from "lucide-react"
import { useEffect, useState } from "react"
import { type ContentBlockDto, type Host, hostBaseUrl } from "@/api"
import { Dialog, DialogContent } from "@/components/ui/dialog"
import { OverlayHeader } from "@/components/ui/overlay-header"

/** The whole address of a block's bytes on the daemon of `host`. */
function blobUrl(host: Host, blob: string): string {
  return `${hostBaseUrl(host) ?? ""}${blob}`
}

/** Each block that is not text, in its order. Text blocks draw nothing here. */
export function MediaBlocks({ host, blocks }: { host: Host; blocks: readonly ContentBlockDto[] }) {
  const media = blocks.filter((block) => block.type !== "text")
  if (media.length === 0) return null
  return (
    <div className="mt-1 space-y-1">
      {media.map((block, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the blocks of one content, never reordered
        <MediaBlock key={index} host={host} block={block} />
      ))}
    </div>
  )
}

function MediaBlock({ host, block }: { host: Host; block: ContentBlockDto }) {
  switch (block.type) {
    case "text":
      return null
    case "image": {
      const src = block.blob ? blobUrl(host, block.blob) : block.uri
      if (!src) return <LinkRow icon="file" label="Image" detail={block.mime_type} />
      const alt = block.uri ? `Image ${block.uri}` : "Image"
      return block.blob && isTauri() ? (
        <FetchedImage url={src} alt={alt} />
      ) : (
        <ImageView src={src} alt={alt} />
      )
    }
    case "audio":
      return (
        <LinkRow
          icon="audio"
          label="Audio"
          detail={block.mime_type}
          href={block.blob ? blobUrl(host, block.blob) : undefined}
        />
      )
    case "resource":
      return (
        <LinkRow
          icon="file"
          label="Resource"
          detail={block.uri}
          href={block.blob ? blobUrl(host, block.blob) : block.uri}
        />
      )
    case "resource_link":
      return (
        <LinkRow
          icon="link"
          label="Resource link"
          detail={block.title ?? block.name}
          href={block.uri}
        />
      )
  }
}

/** A daemon image as a `blob:` URL, which lives as long as the image shows. */
function FetchedImage({ url, alt }: { url: string; alt: string }) {
  const [src, setSrc] = useState<string>()
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    const controller = new AbortController()
    let made: string | undefined
    setSrc(undefined)
    setFailed(false)
    fetch(url, { signal: controller.signal })
      .then(async (response) => {
        if (!response.ok) throw new Error(`HTTP ${response.status}`)
        const bytes = await response.blob()
        if (controller.signal.aborted) return
        made = URL.createObjectURL(bytes)
        setSrc(made)
      })
      .catch(() => {
        if (!controller.signal.aborted) setFailed(true)
      })
    return () => {
      controller.abort()
      if (made) URL.revokeObjectURL(made)
    }
  }, [url])
  if (failed) return <LinkRow icon="file" label="Image" detail="could not be read" />
  return src ? <ImageView src={src} alt={alt} /> : null
}

function ImageView({ src, alt }: { src: string; alt: string }) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <button type="button" aria-label={`Open image: ${alt}`} onClick={() => setOpen(true)}>
        <img
          src={src}
          alt={alt}
          className="max-h-80 max-w-full rounded-md border border-border/60"
        />
      </button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-h-[calc(100dvh-2rem)] overflow-auto sm:max-w-[calc(100vw-2rem)]">
          <OverlayHeader title="Full-size image" />
          <img src={src} alt={alt} className="max-w-none self-start" />
        </DialogContent>
      </Dialog>
    </>
  )
}

const ICONS = { audio: FileAudioIcon, file: FileIcon, link: LinkIcon }

function LinkRow({
  icon,
  label,
  detail,
  href,
}: {
  icon: keyof typeof ICONS
  label: string
  detail?: string | null
  href?: string
}) {
  const Icon = ICONS[icon]
  return (
    <div
      data-content-row={label}
      className="flex min-w-0 items-center gap-2 rounded-md border border-border/60 px-2 py-1 font-mono text-xs"
    >
      <Icon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
      <span className="shrink-0 text-muted-foreground">{label}</span>
      {href ? (
        <a href={href} className="min-w-0 truncate text-foreground underline underline-offset-2">
          {detail || href}
        </a>
      ) : (
        <span className="min-w-0 truncate">{detail}</span>
      )}
    </div>
  )
}
