import { ChevronDownIcon, ShapesIcon } from "lucide-react"
import { useEffect, useId, useRef, useState } from "react"
import { LucideIcon, loadLucideIcons } from "@/components/lucide-icon"
import { Button } from "@/components/ui/button"
import { Field, FieldError, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"

const PAGE_SIZE = 30

export function HostIconField({
  value,
  onChange,
  error,
}: {
  value: string
  onChange: (value: string) => void
  error?: { message?: string }
}) {
  const id = useId()
  const [open, setOpen] = useState(false)
  const search = useRef<HTMLInputElement>(null)
  return (
    <Field data-invalid={error ? true : undefined}>
      <FieldLabel id={id}>Icon</FieldLabel>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger
          aria-labelledby={`${id} ${id}-value`}
          aria-invalid={error ? true : undefined}
          render={<Button type="button" variant="outline" className="w-fit" />}
        >
          <span className="size-4">
            <LucideIcon name={value} fallback={ShapesIcon} />
          </span>
          <span id={`${id}-value`}>{value || "Default"}</span>
          <ChevronDownIcon />
        </PopoverTrigger>
        <PopoverContent
          aria-label="Host icon"
          align="start"
          initialFocus={search}
          className="max-h-(--available-height) max-w-(--available-width) overflow-auto"
        >
          {open ? (
            <IconChoices
              search={search}
              value={value}
              onPick={(icon) => {
                onChange(icon)
                setOpen(false)
              }}
            />
          ) : null}
        </PopoverContent>
      </Popover>
      {error ? <FieldError errors={[error]} /> : null}
    </Field>
  )
}

function IconChoices({
  search,
  value,
  onPick,
}: {
  search: React.RefObject<HTMLInputElement | null>
  value: string
  onPick: (icon: string) => void
}) {
  const [names, setNames] = useState<string[]>()
  const [failed, setFailed] = useState(false)
  const [filter, setFilter] = useState("")
  const [page, setPage] = useState(0)
  useEffect(() => {
    let current = true
    void loadLucideIcons()
      .then((icons) => {
        if (current) setNames(Object.keys(icons).sort())
      })
      .catch(() => {
        if (current) setFailed(true)
      })
    return () => {
      current = false
    }
  }, [])

  const query = filter.trim().toLowerCase().replace(/\s+/g, "-")
  const matches = names?.filter((name) => name.includes(query))
  const pages = Math.ceil((matches?.length ?? 0) / PAGE_SIZE)
  return (
    <>
      <Input
        ref={search}
        aria-label="Search icons"
        placeholder="Search icons"
        value={filter}
        onChange={(event) => {
          setFilter(event.target.value)
          setPage(0)
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.preventDefault()
        }}
      />
      <Button type="button" variant="ghost" className="justify-start" onClick={() => onPick("")}>
        Use default icon
      </Button>
      <div className="grid grid-cols-6 gap-1">
        {matches?.slice(page * PAGE_SIZE, (page + 1) * PAGE_SIZE).map((name) => (
          <Button
            key={name}
            type="button"
            variant={name === value ? "secondary" : "ghost"}
            size="icon"
            aria-label={name}
            aria-pressed={name === value}
            title={name}
            onClick={() => onPick(name)}
          >
            <LucideIcon name={name} />
          </Button>
        ))}
      </div>
      {!names || matches?.length === 0 ? (
        <p role="status" className="text-muted-foreground">
          {failed ? "Could not load icons" : names ? "No matching icons" : "Loading icons…"}
        </p>
      ) : null}
      {pages > 1 ? (
        <div className="flex items-center justify-between gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={page === 0}
            onClick={() => setPage(page - 1)}
          >
            Previous
          </Button>
          <span aria-live="polite">
            {page + 1} of {pages}
          </span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={page + 1 === pages}
            onClick={() => setPage(page + 1)}
          >
            Next
          </Button>
        </div>
      ) : null}
    </>
  )
}
