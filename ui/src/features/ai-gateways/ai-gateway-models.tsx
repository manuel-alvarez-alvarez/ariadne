/**
 * The models one gateway lists now, with the decision models marked. A gateway
 * that does not answer shows the daemon's own reason.
 */

import { useQuery } from "@tanstack/react-query"

import { Badge } from "@/components/ui/badge"
import { Skeleton } from "@/components/ui/skeleton"
import { aiGatewayModelsQueryOptions } from "./queries"

export function AiGatewayModels({ name }: { name: string }) {
  const {
    data: models,
    error,
    isFetching,
  } = useQuery({
    ...aiGatewayModelsQueryOptions(name),
    // No event follows the gateway's own list, so each opening reads it again,
    // and a gateway that does not answer says so without retries.
    staleTime: 0,
    retry: false,
  })

  if (error && !isFetching) {
    return (
      <p role="alert" className="text-sm text-destructive">
        {error.message}
      </p>
    )
  }
  if (!models) return <Skeleton aria-label={`Loading models of ${name}`} className="h-6 w-full" />
  if (models.length === 0) {
    return <p className="text-sm text-muted-foreground">This gateway lists no models.</p>
  }
  return (
    <ul aria-label={`Models of ${name}`} className="flex flex-col gap-1">
      {models.map((model) => (
        <li key={model.id} className="flex flex-wrap items-center gap-2">
          <span className="font-mono break-all">{model.id}</span>
          <span className="text-muted-foreground">{model.model_type ?? "—"}</span>
          {model.decision ? <Badge variant="secondary">decision</Badge> : null}
        </li>
      ))}
    </ul>
  )
}
