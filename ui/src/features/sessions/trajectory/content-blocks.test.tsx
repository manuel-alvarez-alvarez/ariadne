// @vitest-environment jsdom

import { render, screen, waitFor } from "@testing-library/react"
import { expect, it, vi } from "vitest"

import { daemonFetch } from "@/test/harness"

import { MediaBlocks } from "./content-blocks"

it("shows a daemon image of the packaged app from a blob: URL, which it frees after", async () => {
  vi.stubGlobal("isTauri", true)
  const made = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:app/1")
  const freed = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {})
  daemonFetch.mockResolvedValue(new Response("png-bytes"))

  const view = render(
    <MediaBlocks
      host="local"
      blocks={[{ type: "image", blob: "/v1/blob/1", mime_type: "image/png" }]}
    />,
  )

  const image = await screen.findByRole("img", { name: "Image" })
  expect(image.getAttribute("src")).toBe("blob:app/1")
  expect(String(daemonFetch.mock.calls[0]?.[0])).toBe("http://127.0.0.1:7676/v1/blob/1")
  view.unmount()
  await waitFor(() => expect(freed).toHaveBeenCalledWith("blob:app/1"))
  made.mockRestore()
  freed.mockRestore()
})
