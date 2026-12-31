import { type QueryClient, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query"

import {
  api,
  type Host,
  LOCAL_HOST,
  type ModelDto,
  qk,
  type SetModelEnabledRequest,
  type SetModelRankRequest,
  type SyncModelEntry,
  unwrap,
} from "@/api"

/**
 * The catalog an agent can be pinned to: every model of every registry agent, with
 * the efforts each one takes and whether an agent can be staffed on it.
 *
 * One unfiltered list — the picker narrows it client-side, and the daemon
 * takes no filters — so it is keyed once and shared by every screen that
 * chooses a model.
 */
export function modelsQueryOptions(host: Host) {
  return queryOptions({
    queryKey: qk.models.list(host),
    queryFn: () => unwrap(api(host).GET("/v1/models")),
  })
}

/**
 * `GET /v1/models/ranking` — how far the ranking that a refresh started on
 * this host is, or how the last one ended. `model_ranking_updated` moves it.
 */
export function modelRankingQueryOptions(host: Host) {
  return queryOptions({
    queryKey: qk.models.ranking(host),
    queryFn: () => unwrap(api(host).GET("/v1/models/ranking")),
  })
}

/** What a write answers for one model: the two fields a write moves. */
type ModelState = Pick<ModelDto, "id" | "enabled"> & { rank?: ModelDto["rank"] }

/**
 * The writes below all go to `local`, which owns the rank and the switch of
 * every model and pushes them to the other hosts (hosts). That holds for a model
 * only a remote host discovered, too.
 *
 * The catalog has no detail key, so each answer is written into every list
 * the screen reads, in place: a screen of controls must not flicker back to
 * the old answer, and a model `local` does not list has no row of its own to
 * show it by, only the one of the host that does. Only `local`'s list is
 * refetched, since it is the one written to; another host is told by the
 * push, and its list is read again when `host_updated` says its sync ended.
 */
function patchModels(queryClient: QueryClient, hosts: readonly Host[], updated: ModelState[]) {
  const byId = new Map(updated.map((model) => [model.id, model]))
  for (const host of hosts) {
    queryClient.setQueryData(qk.models.list(host), (models: ModelDto[] | undefined) =>
      models?.map((model) => {
        const state = byId.get(model.id)
        return state ? { ...model, enabled: state.enabled, rank: state.rank ?? null } : model
      }),
    )
  }
  void queryClient.invalidateQueries({ queryKey: qk.models.lists(LOCAL_HOST) })
}

/**
 * Turns one model of the catalog on or off.
 *
 * The id rides in the body rather than the path because a model id carries
 * both `:` and, for the ids opencode discovers, `/` — which is a path of its
 * own, not a segment of one. `hosts` are the lists the screen reads.
 */
export function useSetModelEnabled(hosts: readonly Host[]) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: SetModelEnabledRequest) =>
      unwrap(api(LOCAL_HOST).PUT("/v1/models/enabled", { body })),
    onSuccess: (updated) => patchModels(queryClient, hosts, [updated]),
  })
}

/**
 * Ranks one model of the catalog, or clears its rank with a `null`.
 *
 * The id rides in the body for the same reason as {@link useSetModelEnabled}:
 * a model id carries `:` and, for opencode's, `/`.
 */
export function useSetModelRank(hosts: readonly Host[]) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: SetModelRankRequest) =>
      unwrap(api(LOCAL_HOST).PUT("/v1/models/rank", { body })),
    onSuccess: (updated) => patchModels(queryClient, hosts, [updated]),
  })
}

/**
 * Sets the rank or the switch of several models in one call, all or none: a
 * `409` says the batch would have left no model on, and nothing changed. An
 * entry leaves a field out where it is not to move; a `null` rank clears it.
 */
export function useBatchUpdateModels(hosts: readonly Host[]) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (models: SyncModelEntry[]) =>
      unwrap(api(LOCAL_HOST).PUT("/v1/models/batch", { body: { models } })),
    onSuccess: (answer) => patchModels(queryClient, hosts, answer.models),
  })
}
