/**
 * Which terminal "Open console" starts on this machine. The desktop app's own
 * native side keeps and validates the choice, so a browser tab, which opens no
 * terminal, shows nothing here.
 */

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { invoke, isTauri } from "@tauri-apps/api/core"
import { useState } from "react"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"

type TerminalChoice =
  | { kind: "automatic" }
  | { kind: "known"; id: string }
  | { kind: "custom"; command: string }

interface TerminalSettingsState {
  choice: TerminalChoice
  options: { id: string; name: string; installed: boolean }[]
  error: string | null
}

const KEY = ["local", "terminalSettings", "detail"] as const

/** A native command rejects with a bare string. */
async function call(command: string, args?: { choice: TerminalChoice }) {
  try {
    return await invoke<TerminalSettingsState>(command, args)
  } catch (error) {
    throw new Error(String(error))
  }
}

function selectValue(choice: TerminalChoice): string {
  return choice.kind === "known" ? `known:${choice.id}` : choice.kind
}

export function TerminalSettings() {
  if (!isTauri()) return null
  return <TerminalControls />
}

function TerminalControls() {
  const queryClient = useQueryClient()
  const settings = useQuery({
    queryKey: KEY,
    queryFn: () => call("terminal_settings"),
    // No event tells of a terminal installed or removed, so each open asks again.
    staleTime: 0,
    retry: false,
  })
  // The command being typed; null while the saved choice is what shows.
  const [draft, setDraft] = useState<string | null>(null)
  const save = useMutation({
    mutationFn: (choice: TerminalChoice) => call("set_terminal", { choice }),
    // A read still under way holds the choice from before this save.
    onMutate: () => queryClient.cancelQueries({ queryKey: KEY }),
    onSuccess: (state) => {
      queryClient.setQueryData(KEY, state)
      setDraft(null)
      toast.success("Terminal updated")
    },
  })

  const choice = settings.data?.choice
  const saved = choice?.kind === "custom" ? choice.command : null
  const command = draft ?? saved
  const problem = save.error ?? settings.error
  const unreadable = Boolean(settings.data?.error)
  const message = problem?.message ?? settings.data?.error

  function saveCommand() {
    if (command !== null) save.mutate({ kind: "custom", command })
  }

  return (
    <Field data-invalid={message ? "" : undefined}>
      <FieldLabel htmlFor="terminal-choice">Terminal</FieldLabel>
      <select
        id="terminal-choice"
        className="min-w-0 rounded-md border bg-background p-1 text-sm"
        disabled={!choice || save.isPending}
        value={
          command !== null ? "custom" : unreadable ? "" : choice ? selectValue(choice) : "automatic"
        }
        onChange={(event) => {
          const { value } = event.target
          save.reset()
          if (value === "custom") {
            setDraft(saved ?? "")
          } else {
            save.mutate(
              value === "automatic"
                ? { kind: "automatic" }
                : { kind: "known", id: value.slice("known:".length) },
            )
          }
        }}
      >
        {/* With no choice selected, picking Automatic is a change and saves it. */}
        {unreadable && (
          <option value="" disabled>
            Choose a terminal
          </option>
        )}
        <option value="automatic">Automatic</option>
        {settings.data?.options.map((option) => (
          <option key={option.id} value={`known:${option.id}`}>
            {option.installed ? option.name : `${option.name} (not installed)`}
          </option>
        ))}
        <option value="custom">Custom command</option>
      </select>
      {command !== null && (
        <div className="flex gap-2">
          <Input
            aria-label="Terminal command"
            className="font-mono"
            value={command}
            placeholder="wezterm start -- {command}"
            spellCheck={false}
            autoComplete="off"
            aria-invalid={message ? true : undefined}
            onChange={(event) => {
              setDraft(event.target.value)
              save.reset()
            }}
            onKeyDown={(event) => {
              // Enter would submit the dialog's form, which saves the daemon URL.
              if (event.key !== "Enter") return
              event.preventDefault()
              saveCommand()
            }}
          />
          <Button type="button" variant="outline" disabled={save.isPending} onClick={saveCommand}>
            Save command
          </Button>
        </div>
      )}
      {message && <FieldError>{message}</FieldError>}
      <FieldDescription>
        {command !== null ? (
          <>
            A program and its arguments. <code className="font-mono">{"{command}"}</code> stands for
            the attach command and is an argument of its own.
          </>
        ) : (
          "Where Open console runs on this machine. Automatic lets the system pick."
        )}
      </FieldDescription>
    </Field>
  )
}
