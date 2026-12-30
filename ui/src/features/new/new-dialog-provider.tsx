/**
 * The one New dialog of the app, and what opens after its create.
 *
 * The shell mounts this around every screen. A screen opens the dialog with
 * `useOpenNew` (`open-new-context.ts`). A task opens its panel at once. A
 * session and a goal wait for their agent in {@link Starting}, then open its
 * console, or their own panel where no agent comes.
 */

import { type ReactNode, useCallback, useState } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"
import { toast } from "sonner"

import { goalPanelTo, paths, sessionTerminalFrom, taskPanelFrom } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"

import { type Created, NewDialog } from "./new-dialog"
import { type NewRequest, OpenNewContext } from "./open-new-context"
import { Starting, type StartOutcome } from "./starting"

export function NewDialogProvider({ children }: { children: ReactNode }) {
  const [request, setRequest] = useState<NewRequest>({})
  const [open, setOpen] = useState(false)
  /** The session or goal whose agent has not come up yet. */
  const [starting, setStarting] = useState<Created | null>(null)
  const lastKind = useSettingsStore((state) => state.lastNewKind)
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const [search] = useSearchParams()

  const openNew = useCallback((next: NewRequest) => {
    setRequest(next)
    setOpen(true)
  }, [])

  /** The panel of what was made: the task's, over any screen, or the goal's, on the board. */
  function openPanel({ kind, host, id }: Created) {
    if (kind === "goal") {
      const onBoard = pathname === paths.goals()
      void navigate(onBoard ? goalPanelTo(search, id, host) : paths.goal(id, host))
      return
    }
    const target = taskPanelFrom(pathname, search, id, host)
    void navigate(target, { replace: target.replace })
  }

  function onStarted(created: Created, outcome: StartOutcome) {
    setStarting(null)
    if (outcome.session !== null) {
      void navigate(sessionTerminalFrom(pathname, search, outcome.session, created.host))
      return
    }
    openPanel(created)
    // The panel does not say why an agent has not come, so this stays until it is read.
    if (outcome.reason !== null)
      toast.warning(`The ${created.kind} did not start`, {
        description: outcome.reason,
        duration: Number.POSITIVE_INFINITY,
        closeButton: true,
      })
  }

  return (
    <OpenNewContext.Provider value={openNew}>
      {children}
      <NewDialog
        open={open}
        onOpenChange={setOpen}
        initialKind={request.kind ?? lastKind}
        issue={request.issue}
        finalFocus={request.finalFocus}
        onCreated={(created) =>
          created.kind === "task" ? openPanel(created) : setStarting(created)
        }
      />
      {starting ? (
        <Starting
          key={starting.id}
          created={starting}
          onDone={(outcome) => onStarted(starting, outcome)}
          onClose={() => setStarting(null)}
        />
      ) : null}
    </OpenNewContext.Provider>
  )
}
