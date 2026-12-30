/**
 * One agent's skills, as a form control: comma-separated names, with the
 * catalog behind them as suggestions.
 *
 * Free text against a list rather than a closed select, because the catalog is
 * the user's to extend and a task may name a skill written a minute ago. The
 * daemon is what refuses a name nothing answers to; this only offers the ones
 * it knows and says so where a name is not among them.
 */

import type { Ref } from "react"
import type { Control, FieldPath, FieldValues } from "react-hook-form"
import { Controller } from "react-hook-form"

import { Input } from "@/components/ui/input"
import { cn } from "@/lib/format"

import { parseSkillNames } from "./parse"

interface SkillsFieldProps {
  id?: string
  ariaLabel?: string
  /** Every skill the daemon knows, offered as completions. */
  suggestions: string[]
  invalid?: boolean
  className?: string
}

/** The control outside react-hook-form, for a form that holds its own values. */
export function SkillsField({
  value,
  onChange,
  onBlur,
  name,
  inputRef,
  id,
  ariaLabel,
  suggestions,
  invalid,
  className,
}: SkillsFieldProps & {
  value: string
  onChange: (value: string) => void
  onBlur?: () => void
  /** The form's name for it, which also names its list of suggestions. */
  name: string
  inputRef?: Ref<HTMLInputElement>
}) {
  // One list per control id, so two rows on the same screen do not share one.
  const listId = `${id ?? name}-skills`
  const unknown = parseSkillNames(value).filter((skill) => !suggestions.includes(skill))
  return (
    <div className={cn("flex min-w-0 flex-col gap-1", className)}>
      <Input
        id={id}
        list={listId}
        aria-label={ariaLabel}
        aria-invalid={invalid ? true : undefined}
        autoComplete="off"
        spellCheck={false}
        placeholder="coding, testing"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onBlur={onBlur}
        name={name}
        ref={inputRef}
      />
      <datalist id={listId}>
        {suggestions.map((skill) => (
          <option key={skill} value={skill} />
        ))}
      </datalist>
      {/* Said, not enforced: the catalog may simply not have loaded, and
          the daemon is the one that decides. */}
      {suggestions.length > 0 && unknown.length > 0 ? (
        <p className="text-muted-foreground text-xs">
          No skill named {unknown.map((skill) => `“${skill}”`).join(", ")}.
        </p>
      ) : null}
    </div>
  )
}

export function SkillsInput<T extends FieldValues>({
  control,
  name,
  ...props
}: SkillsFieldProps & { control: Control<T>; name: FieldPath<T> }) {
  return (
    <Controller
      control={control}
      name={name}
      render={({ field: { ref, value, ...field } }) => (
        <SkillsField {...props} {...field} inputRef={ref} value={String(value ?? "")} />
      )}
    />
  )
}
