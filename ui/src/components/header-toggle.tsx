import { Button } from "@/components/ui/button"

/** An on/off control of the screen header: one button with its text inside, filled while on. */
export function HeaderToggle({
  label,
  pressed,
  onChange,
}: {
  label: string
  pressed: boolean
  onChange: (next: boolean) => void
}) {
  return (
    <Button
      variant={pressed ? "secondary" : "outline"}
      aria-pressed={pressed}
      onClick={() => onChange(!pressed)}
    >
      {label}
    </Button>
  )
}
