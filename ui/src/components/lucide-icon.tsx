import type { LucideIcon as Icon } from "lucide-react"
import { useEffect, useState } from "react"

export async function loadLucideIcons() {
  const { default: icons } = await import("lucide-react/dynamicIconImports")
  return icons
}

export function LucideIcon({
  name,
  fallback: Fallback,
  className = "size-4",
}: {
  name: string
  fallback?: Icon
  className?: string
}) {
  const [loaded, setLoaded] = useState<{ name: string; icon: Icon }>()
  useEffect(() => {
    let current = true
    if (name) {
      void loadLucideIcons()
        .then(async (icons) => {
          if (!Object.hasOwn(icons, name)) return
          const { default: icon } = await icons[name as keyof typeof icons]()
          if (current) setLoaded({ name, icon })
        })
        .catch(() => {
          // Keep the fallback if the icon's chunk could not load.
        })
    }
    return () => {
      current = false
    }
  }, [name])

  const Glyph = loaded?.name === name ? loaded.icon : Fallback
  return Glyph ? <Glyph aria-hidden="true" className={className} /> : null
}
