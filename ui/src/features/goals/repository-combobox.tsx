/**
 * The repository field of the New dialog and the task form: the registered
 * checkouts, searched rather than scrolled, because the registry is unbounded.
 *
 * It is the same Base UI popover over a cmdk list as the model picker, with the
 * search inside the popup. A pick closes the search, and the field shows the
 * picked checkout as a chip beside the trigger.
 */

import { Popover } from "@base-ui/react/popover"
import { ChevronsUpDownIcon } from "lucide-react"
import { useRef, useState } from "react"

import type { RepositoryDto } from "@/api"
import { Badge } from "@/components/ui/badge"
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command"
import { cn, folderName } from "@/lib/format"

export function RepositoryCombobox({
  id,
  repositories,
  value,
  onChange,
  disabled = false,
  compact = false,
}: {
  /** The trigger's id, for the field's `<label for>`. */
  id: string
  /** Everything registered; the popup filters this, never the value. */
  repositories: RepositoryDto[]
  /** The picked id, or null for none. */
  value: string | null
  onChange: (id: string) => void
  disabled?: boolean
  /** Name the pick by its folder, with the path in its title: for a narrow field. */
  compact?: boolean
}) {
  const [open, setOpen] = useState(false)
  const fieldRef = useRef<HTMLDivElement>(null)
  const searchRef = useRef<HTMLInputElement>(null)

  // An id the registry no longer has shows no chip.
  const picked = repositories.find(({ id }) => id === value)

  return (
    <Popover.Root open={open} onOpenChange={setOpen} modal={false}>
      <div
        ref={fieldRef}
        className="flex min-h-8 w-full flex-wrap items-center gap-1 rounded-lg border border-input bg-transparent p-1 transition-colors focus-within:border-ring focus-within:ring-3 focus-within:ring-ring/50 dark:bg-input/30"
      >
        {picked ? (
          <Badge variant="secondary" className="max-w-full font-mono">
            <span className="truncate" title={compact ? picked.path : undefined}>
              {compact ? folderName(picked.path) : picked.path}
            </span>
          </Badge>
        ) : null}
        <Popover.Trigger
          id={id}
          disabled={disabled}
          role="combobox"
          aria-haspopup="listbox"
          // Filling the rest of the row keeps the whole field clickable, which
          // is what the box would do if it were the control it looks like.
          className={cn(
            "flex flex-1 items-center justify-between gap-2 rounded-md px-1.5 py-0.5 text-left text-sm text-muted-foreground transition-colors outline-none hover:text-foreground focus-visible:text-foreground",
            compact ? "min-w-7" : "min-w-32",
          )}
        >
          <span className="truncate">{picked ? "" : "Select a repository…"}</span>
          <ChevronsUpDownIcon className="size-4 shrink-0 opacity-50" />
        </Popover.Trigger>
      </div>
      <Popover.Portal>
        <Popover.Positioner
          anchor={fieldRef}
          side="bottom"
          align="start"
          sideOffset={4}
          className="isolate z-50"
        >
          <Popover.Popup
            initialFocus={searchRef}
            className="w-(--anchor-width) min-w-80 rounded-lg bg-popover text-popover-foreground shadow-md ring-1 ring-foreground/10 data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0"
          >
            <Command label="Search repositories">
              <CommandInput ref={searchRef} placeholder="Search repositories…" />
              <CommandList label="Repositories" className="max-h-64">
                <CommandEmpty>No matching repositories.</CommandEmpty>
                {repositories.map((repository) => {
                  const selected = repository.id === value
                  return (
                    <CommandItem
                      key={repository.id}
                      // Ids are what the form holds and paths are what is read,
                      // so the searchable text is spelled out as keywords.
                      value={repository.id}
                      keywords={[
                        repository.path,
                        repository.base_branch,
                        ...(repository.description ? [repository.description] : []),
                      ]}
                      data-checked={selected ? "true" : "false"}
                      onSelect={() => {
                        onChange(repository.id)
                        setOpen(false)
                      }}
                    >
                      <div className="flex min-w-0 flex-1 flex-col">
                        <span className="flex flex-wrap items-baseline gap-x-2">
                          <span className="truncate font-mono text-[13px]">{repository.path}</span>
                          <span className="font-mono text-xs text-muted-foreground">
                            {repository.base_branch}
                          </span>
                        </span>
                        {repository.description ? (
                          <span className="truncate text-xs text-muted-foreground">
                            {repository.description}
                          </span>
                        ) : null}
                      </div>
                      {/* cmdk owns `aria-selected` for the highlight, so being
                          picked has to be said in words of its own. */}
                      {selected ? <span className="sr-only">Selected</span> : null}
                    </CommandItem>
                  )
                })}
              </CommandList>
            </Command>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  )
}
