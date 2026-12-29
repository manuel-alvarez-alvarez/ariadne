import { ArrowRightLeftIcon, PlayIcon, SkullIcon } from "lucide-react"
import { useRef, useState } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"

import type { Host, SessionDto } from "@/api"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { sessionMenuEntries } from "@/lib/clipboard"
import { sessionTerminalFrom } from "@/routes/paths"

import {
  KillSessionDialog,
  SwitchSessionDialog,
  useResumeAction,
  useSessionGoalCancelled,
} from "./session-actions"
import { isLiveStatus } from "./session-display"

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
  const [readActions, setReadActions] = useState(false)
  const { cancelled, checking } = useSessionGoalCancelled(host, session, readActions)
  const resume = useResumeAction(host, onSelect)
  const live = isLiveStatus(session.status)
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const [search] = useSearchParams()
  const entries = sessionMenuEntries(session.id, host, {
    open: () => void navigate(sessionTerminalFrom(pathname, search, session.id, host)),
  })

  function openDialog(kind: SessionRowDialog["kind"]) {
    onDialog({ kind, host, session, trigger: trigger.current, onSelect })
  }

  return (
    <RowMenu
      name={session.id}
      triggerRef={trigger}
      busy={resume.pending}
      onOpenChange={(open) => {
        if (open) setReadActions(true)
      }}
    >
      <RowMenuItem
        label="Open"
        onClick={() => {
          trigger.current?.focus({ preventScroll: true })
          onSelect(session)
        }}
      />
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
    </RowMenu>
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
