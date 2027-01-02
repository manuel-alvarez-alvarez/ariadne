/**
 * The one New dialog of the app, and the panel of the task it creates.
 *
 * The shell mounts this around every screen. A screen opens the dialog with
 * `useOpenNew` (`open-new-context.ts`).
 */

import { type ReactNode, useCallback, useState } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"

import { LOCAL_HOST } from "@/api"
import { taskPanelFrom } from "@/routes/paths"

import { NewDialog } from "./new-dialog"
import { type NewRequest, OpenNewContext } from "./open-new-context"

export function NewDialogProvider({ children }: { children: ReactNode }) {
  const [request, setRequest] = useState<NewRequest>({})
  const [open, setOpen] = useState(false)
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const [search] = useSearchParams()

  const openNew = useCallback((next: NewRequest) => {
    setRequest(next)
    setOpen(true)
  }, [])

  return (
    <OpenNewContext.Provider value={openNew}>
      {children}
      <NewDialog
        open={open}
        onOpenChange={setOpen}
        issue={request.issue}
        finalFocus={request.finalFocus}
        onCreated={(task) => {
          const target = taskPanelFrom(pathname, search, task, LOCAL_HOST)
          void navigate(target, { replace: target.replace })
        }}
      />
    </OpenNewContext.Provider>
  )
}
