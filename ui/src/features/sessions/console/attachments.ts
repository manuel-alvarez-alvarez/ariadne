/**
 * What the composer attaches to a message (desktop-app, "Attachments of a message"): the images the
 * user pasted, dropped or chose, and the paths an `@` completion picked.
 */

import type { InputAttachment } from "@/api"

/** One attachment of the draft. */
export type DraftAttachment =
  | { id: string; type: "image"; name: string; mimeType: string; data: string }
  | { id: string; type: "file"; path: string }

/** The reason the image controls give where the agent takes none. */
export const NO_IMAGES = "This agent takes no images."

export function attachmentName(one: DraftAttachment): string {
  return one.type === "image" ? one.name : one.path
}

/** The attachment as the input route takes it. */
export function wireAttachment(one: DraftAttachment): InputAttachment {
  return one.type === "image"
    ? { type: "image", mime_type: one.mimeType, data: one.data }
    : { type: "file", path: one.path }
}

/** The files of a paste, a drop or a file dialog that are images. */
export function imagesOf(files: Iterable<File>): File[] {
  return Array.from(files).filter((file) => file.type.startsWith("image/"))
}

let imageCount = 0

/** An image file as an attachment, its bytes in base64. */
export function readImage(file: File): Promise<DraftAttachment> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = () => reject(reader.error ?? new Error(`could not read ${file.name}`))
    reader.onload = () => {
      const url = String(reader.result)
      imageCount += 1
      resolve({
        id: `image:${imageCount}`,
        type: "image",
        name: file.name || "image",
        mimeType: file.type,
        data: url.slice(url.indexOf(",") + 1),
      })
    }
    reader.readAsDataURL(file)
  })
}

/**
 * The `@word` the cursor stands in: where its `@` is and what follows it up
 * to the cursor. An `@` inside a word, as in an address, is none.
 */
export function mentionAt(
  draft: string,
  cursor: number,
): { start: number; query: string } | undefined {
  const found = /(?:^|\s)@([^\s@]*)$/.exec(draft.slice(0, cursor))
  if (!found) return undefined
  const query = found[1] ?? ""
  return { start: cursor - query.length - 1, query }
}
