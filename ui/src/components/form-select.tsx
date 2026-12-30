/**
 * A form's select, wired to react-hook-form, with the options it offers.
 *
 * Six of these across four dialogs were each spelling out the same `Controller`
 * around the same trigger/content pair, and disagreeing on the details that
 * matter: the trigger has to be given `items` or it shows the raw value the
 * field holds — a profile id, not a profile's name — and an empty selection has
 * to be `null` going in and the empty string coming out, because that is what
 * the zod schemas validate against.
 *
 * The `Field` around it stays at the call site: some of these are one field of
 * a form and some are one row of a repeated list, next to the button that
 * removes the row.
 */

import type { ReactNode } from "react"
import type { Control, FieldPath, FieldValues } from "react-hook-form"
import { Controller } from "react-hook-form"

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { cn } from "@/lib/format"

/** One choice: what the trigger and the list call it, and what is stored. */
interface SelectOption {
  label: string
  value: string
  /** A choice that is listed but cannot be picked. */
  disabled?: boolean
}

interface SelectFieldProps {
  /** For the fields a `<FieldLabel htmlFor>` points at. */
  id?: string
  /** For the rows of a repeated list, which have no label of their own. */
  ariaLabel?: string
  options: SelectOption[]
  placeholder?: string
  disabled?: boolean
  invalid?: boolean
  className?: string
  /** A richer item body than its label — a path in mono, a title beside its id. */
  renderOption?: (option: SelectOption) => ReactNode
  /** The body on the trigger, where it is not the item's own. */
  renderValue?: (option: SelectOption) => ReactNode
}

/** The same select outside react-hook-form, for a form that holds its own values. */
export function ValueSelect({
  value,
  onChange,
  id,
  ariaLabel,
  options,
  placeholder,
  disabled,
  invalid,
  className,
  renderOption,
  renderValue = renderOption,
}: SelectFieldProps & { value: string; onChange: (value: string | null) => void }) {
  return (
    <Select
      value={value || null}
      onValueChange={(next, { reason }) => {
        // Base UI puts the first value it had back when the options lose the
        // current one. Nobody picked that, so the value stays.
        if (reason === "none" && !options.some((option) => option.value === value)) return
        onChange(next)
      }}
      disabled={disabled}
      // Without this the trigger would show the stored value rather than
      // the option's label.
      items={
        renderValue
          ? options.map((option) => ({ value: option.value, label: renderValue(option) }))
          : options
      }
    >
      <SelectTrigger
        id={id}
        aria-label={ariaLabel}
        aria-invalid={invalid ? true : undefined}
        className={cn("w-full", className)}
      >
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent>
        {options.map((option) => (
          <SelectItem key={option.value} value={option.value} disabled={option.disabled}>
            {renderOption ? renderOption(option) : option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}

export function FormSelect<V extends FieldValues>({
  control,
  name,
  ...select
}: SelectFieldProps & {
  control: Control<V>
  name: FieldPath<V>
}) {
  return (
    <Controller
      control={control}
      name={name}
      render={({ field }) => (
        <ValueSelect
          {...select}
          value={field.value}
          onChange={(value) => field.onChange(value ?? "")}
        />
      )}
    />
  )
}
