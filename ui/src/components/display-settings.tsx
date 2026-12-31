/**
 * What this window shows and how it looks: the theme, and the hosts that the
 * screens read (desktop-app,
 * "Host picker in the settings", "One settings section at a time"). Both are written as they
 * change.
 */

import { useTheme } from "next-themes"

import { useHosts } from "@/api"
import { ValueSelect } from "@/components/form-select"
import { HostPicker } from "@/components/host-picker"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { useHasNamedHosts } from "@/hooks/use-host-filter"

const THEMES = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "system", label: "System" },
]

export function DisplaySettings({ onManageHosts }: { onManageHosts: () => void }) {
  const { theme, setTheme } = useTheme()
  const { isPending } = useHosts()
  const named = useHasNamedHosts()
  return (
    <>
      <Field>
        <FieldLabel htmlFor="display-theme">Theme</FieldLabel>
        <ValueSelect
          id="display-theme"
          options={THEMES}
          value={theme ?? "system"}
          onChange={(value) => value && setTheme(value)}
        />
        <FieldDescription>System follows the theme of this machine.</FieldDescription>
      </Field>
      {/* With `local` alone there is nothing to pick. */}
      {isPending || named ? (
        <Field>
          <FieldLabel htmlFor="display-host">Host</FieldLabel>
          <div>
            <HostPicker id="display-host" onManage={onManageHosts} />
          </div>
          <FieldDescription>The screens show the work of this host.</FieldDescription>
        </Field>
      ) : null}
    </>
  )
}
