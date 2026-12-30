import { useHosts } from "@/api"
import { hostColor } from "@/lib/host-color"

/** Read the icon and colour from the host row that `host_updated` replaces. */
export function useHostAppearance(name: string) {
  const { hosts, isPending } = useHosts()
  const row = hosts.find((host) => host.name === name)
  return {
    hue: isPending ? null : hostColor(name, row?.color),
    icon: row?.icon ?? "",
  }
}
