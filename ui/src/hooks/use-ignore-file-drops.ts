/**
 * A file dropped where nothing takes it would replace the app with the file:
 * the webview opens it (015, rule 46a). One document-level listener, bound
 * once by the shell, stops that. A drop target handles its drop first.
 */

import { useEffect } from "react"

function ignore(event: DragEvent) {
  if (event.dataTransfer?.types.includes("Files")) event.preventDefault()
}

export function useIgnoreFileDrops(): void {
  useEffect(() => {
    document.addEventListener("dragover", ignore)
    document.addEventListener("drop", ignore)
    return () => {
      document.removeEventListener("dragover", ignore)
      document.removeEventListener("drop", ignore)
    }
  }, [])
}
