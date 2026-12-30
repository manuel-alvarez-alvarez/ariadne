import { CheckIcon, XIcon } from "lucide-react"
import { type RefObject, useLayoutEffect, useRef } from "react"

import { type HeaderAction, HeaderActions } from "@/components/header-actions"
import { HeaderButton } from "@/components/header-button"
import { PageHeaderActions } from "@/components/page-header"

/**
 * The header actions of a document editor: Save and Discard while the document
 * has changes, then the overflow menu with the action on the whole document.
 */
export function EditorActions({
  documentId,
  dirty,
  saving,
  onSave,
  onDiscard,
  action,
  menuLabel,
  controlRef,
}: {
  /** The id of the editor's text box. */
  documentId: string
  dirty: boolean
  saving: boolean
  onSave: () => void
  onDiscard: () => void
  action: HeaderAction
  menuLabel: string
  controlRef: RefObject<HTMLButtonElement | null>
}) {
  // Save and Discard leave the header once the document is clean. The keyboard
  // then goes back to the text, unless the user moved it already.
  const pressed = useRef(false)
  useLayoutEffect(() => {
    if (dirty || !pressed.current) return
    pressed.current = false
    if (document.activeElement && document.activeElement !== document.body) return
    document.getElementById(documentId)?.focus()
  }, [dirty, documentId])

  const press = (run: () => void) => () => {
    pressed.current = true
    run()
  }

  return (
    <PageHeaderActions>
      {dirty ? (
        <>
          <HeaderButton
            icon={<CheckIcon />}
            label={saving ? "Saving…" : "Save"}
            disabled={saving}
            onClick={press(onSave)}
          />
          <HeaderButton
            variant="ghost"
            icon={<XIcon />}
            label="Discard"
            onClick={press(onDiscard)}
          />
        </>
      ) : null}
      <HeaderActions size="icon" actions={[action]} menuLabel={menuLabel} controlRef={controlRef} />
    </PageHeaderActions>
  )
}
