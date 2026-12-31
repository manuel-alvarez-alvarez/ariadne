/**
 * The mode and the config options of a session (desktop-app, "Mode and options in the plus menu"):
 * what the plus
 * menu lists to change them (`console/composer-menu.tsx`), and one line under
 * the status rows for each choice the agent has not confirmed. The session state holds the current values and the choices,
 * so a choice from another console shows here too.
 */

import { XIcon } from "lucide-react"
import { useState } from "react"

import type { TrajectorySnapshotDto } from "@/api"
import { IconButton } from "@/components/icon-button"

type SessionState = TrajectorySnapshotDto["session"]
type ConfigOption = SessionState["config_options"][number]

/** The mode (`optionId` null) or one config option, as the menu lists it. */
export interface Setting {
  optionId: string | null
  name: string
  current: string | null
  values: { value: string; name: string }[]
  /** The value that waits for the agent to confirm it. */
  pending?: string
}

/**
 * The mode of the session first, then each config option that has values. The
 * mode is the option of category `mode` where the agent has one, else its ACP
 * session modes (sessions-terminals-and-logs,
 * "Picker of modes and options").
 */
export function settingsOf(session: SessionState): Setting[] {
  const settingOf = (option: ConfigOption): Setting => ({
    optionId: option.id,
    name: option.name,
    current: option.current_value ?? null,
    values: option.values,
  })
  const modeOption = session.config_options.find((one) => one.category === "mode")
  const modes = session.mode
  const mode: Setting | undefined = modeOption
    ? {
        ...settingOf(modeOption),
        optionId: null,
        name: "Mode",
        current: modes?.current_id ?? modeOption.current_value ?? null,
      }
    : modes
      ? {
          optionId: null,
          name: "Mode",
          current: modes.current_id ?? null,
          values: modes.available.map((one) => ({ value: one.id, name: one.name })),
        }
      : undefined
  return [
    ...(mode ? [mode] : []),
    ...session.config_options.filter((one) => one.category !== "mode").map(settingOf),
  ]
    .filter((setting) => setting.values.length > 0)
    .map((setting) => ({
      ...setting,
      pending: session.choices.find(
        (one) => (one.option_id ?? null) === setting.optionId && !one.error,
      )?.value,
    }))
}

export const nameOf = (setting: Setting | undefined, value: string) =>
  setting?.values.find((one) => one.value === value)?.name ?? value

/** A pending choice, and a refused one with its reason beside the value that stays. */
export function SessionChoices({ session }: { session: SessionState }) {
  const [dismissed, setDismissed] = useState<string[]>([])
  const settings = settingsOf(session)
  const choices = session.choices.filter((one) => !dismissed.includes(one.id))
  if (choices.length === 0) return null
  return (
    <ul aria-label="Unconfirmed choices" className="font-mono text-xs">
      {choices.map((choice) => {
        const optionId = choice.option_id ?? null
        const setting = settings.find((one) => one.optionId === optionId)
        const said = `${setting?.name ?? optionId ?? "Mode"} → ${nameOf(setting, choice.value)}`
        if (!choice.error)
          return (
            <li key={choice.id} role="status" className="truncate text-status-warn-fg">
              {said} · pending
            </li>
          )
        const kept = setting?.current ? `, stays ${nameOf(setting, setting.current)}` : ""
        return (
          <li key={choice.id} className="flex items-start gap-1.5 text-status-danger-fg">
            <span role="alert" className="min-w-0 break-words">
              {said} refused{kept}: {choice.error}
            </span>
            <IconButton
              size="icon-xs"
              icon={<XIcon />}
              label="Dismiss"
              onClick={() => setDismissed((now) => [...now, choice.id])}
            />
          </li>
        )
      })}
    </ul>
  )
}
