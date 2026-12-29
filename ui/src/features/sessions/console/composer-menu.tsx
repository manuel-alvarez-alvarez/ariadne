/**
 * The plus menu beside the composer: Attach image, the mode and the config
 * options of the session (015, rule 136), its actions (Switch agent/model,
 * Resume once it has ended, and Copy loaded transcript), and the agent's slash
 * commands, all searchable. An option opens its values in place of the list.
 *
 * A command is inserted into the composer for editing and is never sent from
 * here. Every entry is a button, so a click, a tap, Enter and Space all pick
 * it, and the arrow keys walk the list from the search field.
 */

import {
  ArrowLeftIcon,
  ArrowRightLeftIcon,
  CheckIcon,
  ClipboardCopyIcon,
  PaperclipIcon,
  PlayIcon,
  PlusIcon,
  SlidersHorizontalIcon,
} from "lucide-react"
import { type KeyboardEvent, useLayoutEffect, useRef, useState } from "react"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { cn } from "@/lib/format"

import { nameOf, type Setting } from "../trajectory/session-settings"
import type { AgentCommand } from "./transcript"

type Entry = {
  key: string
  label: string
  detail?: string
  icon?: React.ReactNode
  disabled?: boolean
  /** The setting whose values it opens; the menu then stays open. */
  setting?: string
  /** Set on a value of a setting: whether it is the current one. */
  checked?: boolean
  run: () => void
}

/** The key of a setting: the mode has no option id. */
const settingKey = (setting: Setting) => `setting:${setting.optionId ?? ""}`

export function ComposerMenu({
  open,
  onOpenChange,
  commands,
  onCommand,
  settings,
  onSetting,
  onFiles,
  noFiles,
  onSwitch,
  onResume,
  resumePending,
  copyLabel,
  onCopy,
  returnFocus,
}: {
  /** `settings` opens it with the keyboard on the first setting. */
  open: boolean | "settings"
  onOpenChange: (open: boolean) => void
  commands: AgentCommand[]
  onCommand: (name: string) => void
  /** The mode and the options that can change; none once the session ended. */
  settings: Setting[]
  onSetting: (optionId: string | null, value: string) => void
  /** Takes the files of the file dialog; none while the session is not live. */
  onFiles?: (files: File[]) => void
  /** Why no image attaches. */
  noFiles?: string
  /** None where the session has no switch to offer. */
  onSwitch?: () => void
  /** None while the session is live. */
  onResume?: () => void
  resumePending: boolean
  copyLabel: string
  onCopy: () => void
  /** Where the keyboard goes after a pick. */
  returnFocus: () => HTMLElement | null
}) {
  const [search, setSearch] = useState("")
  const list = useRef<HTMLDivElement>(null)
  const picked = useRef(false)
  const searchField = useRef<HTMLInputElement>(null)
  const fileInput = useRef<HTMLInputElement>(null)
  /** The setting whose values show; none for the whole menu. */
  const [page, setPage] = useState<string | null>(null)
  /** The entry that takes the keyboard once the list it is in is drawn. */
  const focusNext = useRef<string | null>(null)
  const setting = settings.find((one) => settingKey(one) === page)

  useLayoutEffect(() => {
    const key = focusNext.current
    if (key === null) return
    focusNext.current = null
    const all = items()
    ;(all.find((one) => one.dataset.entry === key) ?? all[0])?.focus()
  })

  const actions: Entry[] = [
    ...(onFiles
      ? [
          {
            key: "attach",
            label: "Attach image",
            detail: noFiles,
            icon: <PaperclipIcon />,
            disabled: noFiles !== undefined,
            run: () => fileInput.current?.click(),
          },
        ]
      : []),
    ...settings.map((one) => ({
      key: settingKey(one),
      label: one.name,
      detail: one.current === null ? undefined : nameOf(one, one.current),
      icon: <SlidersHorizontalIcon />,
      setting: settingKey(one),
      run: () => show(settingKey(one), `value:${one.current}`),
    })),
    ...(onSwitch
      ? [
          {
            key: "switch",
            label: "Switch agent/model",
            icon: <ArrowRightLeftIcon />,
            run: onSwitch,
          },
        ]
      : []),
    ...(onResume && !resumePending
      ? [{ key: "resume", label: "Resume", icon: <PlayIcon />, run: onResume }]
      : []),
    { key: "copy", label: copyLabel, icon: <ClipboardCopyIcon />, run: onCopy },
  ]
  const values: Entry[] | undefined = setting?.values.map((one) => ({
    key: `value:${one.value}`,
    label: one.name,
    detail: setting.pending === one.value ? "pending" : undefined,
    icon: <CheckIcon className={one.value === setting.current ? undefined : "invisible"} />,
    checked: one.value === setting.current,
    run: () => onSetting(setting.optionId, one.value),
  }))
  const entries: Entry[] = values ?? [
    ...actions,
    ...commands.map((command) => ({
      key: `command:${command.name}`,
      label: `/${command.name}`,
      detail: command.description,
      run: () => onCommand(command.name),
    })),
  ]
  const needle = search.trim().toLowerCase()
  const shown = entries.filter((entry) =>
    `${entry.label} ${entry.detail ?? ""}`.toLowerCase().includes(needle),
  )

  /** Show the values of a setting, or the whole menu, with the keyboard on `focus`. */
  function show(next: string | null, focus: string) {
    focusNext.current = focus
    setSearch("")
    setPage(next)
  }

  function pick(entry: Entry) {
    if (entry.setting !== undefined) return entry.run()
    picked.current = entry.key !== "switch"
    onOpenChange(false)
    entry.run()
  }

  function items(): HTMLElement[] {
    return Array.from(list.current?.querySelectorAll<HTMLElement>("button:not(:disabled)") ?? [])
  }

  function onSearchKey(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "ArrowDown") {
      event.preventDefault()
      items()[0]?.focus()
    } else if (event.key === "Enter") {
      const first = shown.find((entry) => !entry.disabled)
      if (!first) return
      event.preventDefault()
      pick(first)
    }
  }

  function onItemKey(event: KeyboardEvent) {
    const all = items()
    const at = all.indexOf(document.activeElement as HTMLElement)
    if (event.key === "ArrowDown") all[Math.min(at + 1, all.length - 1)]?.focus()
    else if (event.key === "ArrowUp") {
      if (at <= 0) searchField.current?.focus()
      else all[at - 1]?.focus()
    } else return
    event.preventDefault()
  }

  // Each opening starts on the whole menu, whoever opened it.
  const shows = open !== false
  const [wasOpen, setWasOpen] = useState(shows)
  if (shows !== wasOpen) {
    setWasOpen(shows)
    if (shows) {
      setSearch("")
      setPage(null)
    }
  }

  const searchLabel = setting ? `Search ${setting.name}` : "Search commands and actions"

  return (
    <Popover open={shows} onOpenChange={onOpenChange}>
      <PopoverTrigger
        render={
          <Button
            size="icon-sm"
            variant="outline"
            aria-label="Commands and session actions"
            type="button"
          />
        }
      >
        <PlusIcon />
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="start"
        className="w-80 gap-1.5"
        initialFocus={() =>
          (open === "settings"
            ? items().find((one) => one.dataset.entry?.startsWith("setting:"))
            : null) ?? searchField.current
        }
        finalFocus={() => {
          const toField = picked.current
          picked.current = false
          return toField ? returnFocus() : true
        }}
      >
        {setting ? (
          <div className="flex items-center gap-1.5">
            <Button
              size="icon-sm"
              variant="ghost"
              type="button"
              aria-label="Back"
              title="Back"
              onClick={() => show(null, settingKey(setting))}
            >
              <ArrowLeftIcon />
            </Button>
            <span className="min-w-0 truncate text-sm">{setting.name}</span>
          </div>
        ) : null}
        <Input
          ref={searchField}
          aria-label={searchLabel}
          placeholder={searchLabel}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          onKeyDown={onSearchKey}
        />
        {/* biome-ignore lint/a11y/useAriaPropsSupportedByRole: the name comes with the role */}
        <div
          ref={list}
          role={setting ? "radiogroup" : undefined}
          aria-label={setting?.name}
          className="max-h-64 overflow-x-hidden overflow-y-auto"
        >
          {shown.length === 0 ? (
            <p className="px-2 py-1.5 text-xs text-muted-foreground">Nothing matches.</p>
          ) : (
            shown.map((entry) => (
              // biome-ignore lint/a11y/useAriaPropsSupportedByRole: the checked state comes with the role
              <button
                key={entry.key}
                type="button"
                data-entry={entry.key}
                role={entry.checked === undefined ? undefined : "radio"}
                aria-checked={entry.checked}
                disabled={entry.disabled}
                onClick={() => pick(entry)}
                onKeyDown={onItemKey}
                title={entry.detail === undefined ? entry.label : `${entry.label} ${entry.detail}`}
                className="flex w-full min-w-0 items-center gap-2 rounded px-2 py-1.5 text-left text-sm outline-none hover:bg-muted focus-visible:bg-muted focus-visible:ring-2 focus-visible:ring-ring/50 disabled:opacity-50 [&_svg]:size-4 [&_svg]:shrink-0"
              >
                {entry.icon}
                <span
                  className={
                    entry.detail === undefined
                      ? "min-w-0 truncate"
                      : cn(
                          "max-w-40 shrink-0 truncate",
                          entry.key.startsWith("command:") && "font-mono",
                        )
                  }
                >
                  {entry.label}
                </span>
                {entry.detail ? (
                  <span className="min-w-0 truncate text-xs text-muted-foreground">
                    {entry.detail}
                  </span>
                ) : null}
              </button>
            ))
          )}
        </div>
      </PopoverContent>
      {/* Outside the popup, which goes when the file dialog opens. */}
      <input
        ref={fileInput}
        type="file"
        accept="image/*"
        multiple
        hidden
        aria-label="Image files"
        onChange={(event) => {
          onFiles?.(Array.from(event.target.files ?? []))
          // The same file can be chosen again.
          event.target.value = ""
        }}
      />
    </Popover>
  )
}
