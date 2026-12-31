import { ArrowRightLeftIcon, PlayIcon, SkullIcon } from "lucide-react"
import { useRef, useState } from "react"

import type { Host, SessionDto } from "@/api"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { sessionMenuEntries } from "@/lib/clipboard"

import {
  KillSessionDialog,
  SwitchSessionDialog,
  useResumeAction,
  useSessionGoalCancelled,
} from "./session-actions"
import { isLiveStatus } from "./session-display"
import { useWebConsole } from "./web-console"

export type SessionRowDialog = {
  kind: "switch" | "kill"
  host: Host
  session: SessionDto
  trigger: HTMLButtonElement | null
  onSelect: (session: SessionDto) => void
}

export function SessionRowMenu({
  host,
  session,
  onSelect,
  onDialog,
}: {
  /** The daemon that owns the row ID. It routes far session aliases to their worker. */
  host: Host
  session: SessionDto
  onSelect: (session: SessionDto) => void
  onDialog: (dialog: SessionRowDialog) => void
}) {
  const trigger = useRef<HTMLButtonElement>(null)
  const menuOpen = useRef(false)
  const afterClose = useRef<(() => void) | null>(null)
  const [openingPanel, setOpeningPanel] = useState(false)
  const resume = useResumeAction(host, (revived) => openPanel(() => onSelect(revived)))

  /**
   * Open a panel once the menu has closed. `PanelSheet` records the active
   * element as its opener, and a menu item is gone when the panel closes.
   */
  function openPanel(open: () => void) {
    if (!menuOpen.current) return open()
    afterClose.current = open
    setOpeningPanel(true)
  }

  function openDialog(kind: SessionRowDialog["kind"]) {
    onDialog({ kind, host, session, trigger: trigger.current, onSelect })
  }

  return (
    <RowMenu
      name={session.id}
      triggerRef={trigger}
      busy={resume.pending}
      restoreFocus={!openingPanel}
      onOpenChange={(open) => {
        if (!open) return
        menuOpen.current = true
        afterClose.current = null
        setOpeningPanel(false)
      }}
      onOpenChangeComplete={(open) => {
        if (open) return
        menuOpen.current = false
        const openNow = afterClose.current
        afterClose.current = null
        if (!openNow) return
        trigger.current?.focus({ preventScroll: true })
        openNow()
      }}
    >
      <SessionMenuItems
        host={host}
        session={session}
        resume={resume}
        onSelect={onSelect}
        openPanel={openPanel}
        openDialog={openDialog}
      />
    </RowMenu>
  )
}

/**
 * The items of an open menu. They read the goal and the task of the session and
 * follow the route, so a closed menu mounts none of them: a table has one menu
 * for each row.
 */
function SessionMenuItems({
  host,
  session,
  resume,
  onSelect,
  openPanel,
  openDialog,
}: {
  host: Host
  session: SessionDto
  resume: ReturnType<typeof useResumeAction>
  onSelect: (session: SessionDto) => void
  openPanel: (open: () => void) => void
  openDialog: (kind: SessionRowDialog["kind"]) => void
}) {
  const { cancelled, checking } = useSessionGoalCancelled(host, session)
  const live = isLiveStatus(session.status)
  const webConsole = useWebConsole({ kind: "session", id: session.id }, host)
  const entries = sessionMenuEntries(
    session.id,
    host,
    webConsole && { open: () => openPanel(webConsole.open) },
  )
  return (
    <>
      <RowMenuItem label="Open" onClick={() => openPanel(() => onSelect(session))} />
      {entries.map((entry) => (
        <RowMenuItem
          key={entry.label}
          label={entry.label}
          disabledReason={entry.disabled ? "Unavailable for this session." : undefined}
          onClick={() => void entry.run()}
        />
      ))}
      {!cancelled ? (
        <RowMenuItem
          label="Switch"
          icon={<ArrowRightLeftIcon />}
          disabledReason={checking ? "Checking goal status…" : undefined}
          onClick={() => openDialog("switch")}
        />
      ) : null}
      {live ? (
        <RowMenuItem
          label="Kill"
          icon={<SkullIcon />}
          destructive
          onClick={() => openDialog("kill")}
        />
      ) : (
        <RowMenuItem
          label="Resume"
          icon={<PlayIcon />}
          pending={resume.pending}
          onClick={() => resume.resume(session.id)}
        />
      )}
    </>
  )
}

/** Owned by the table so a live filter can hide an optimistically killed row. */
export function SessionRowDialogs({
  dialog,
  onClose,
}: {
  dialog: SessionRowDialog | null
  onClose: () => void
}) {
  if (!dialog) return null
  const props = {
    host: dialog.host,
    session: dialog.session,
    open: true,
    onOpenChange: (open: boolean) => {
      if (!open) onClose()
    },
    finalFocus: () => dialog.trigger,
  }
  return dialog.kind === "switch" ? (
    <SwitchSessionDialog {...props} onSwitched={dialog.onSelect} />
  ) : (
    <KillSessionDialog {...props} />
  )
}
