/**
 * The repository screen's reads and writes.
 *
 * Reads follow the app-wide key convention so the SSE dispatcher keeps them
 * live: `repository_created` / `repository_updated` / `repository_deleted`
 * patch `repositories.detail` and invalidate `repositories.lists()`, which is
 * the one list here — the daemon takes no filters on it.
 *
 * The mutations then do the same thing to the cache themselves — `cacheRow` and
 * `dropRow` — for the reason `@/api/queries.ts` gives: REST can be up while the
 * stream is down, and a repository that only appeared once the stream came back
 * would look broken.
 */

import { queryOptions, useMutation, useQueryClient } from "@tanstack/react-query"
import {
  api,
  type CreateRepositoryRequest,
  cacheRow,
  type DetectForgeRequest,
  dropRow,
  type Host,
  qk,
  type SetTunnelRequest,
  type UpdateRepositoryRequest,
  unwrap,
} from "@/api"

/** `GET /v1/repositories` — every registered checkout, path-ordered by the daemon. */
export function repositoriesQueryOptions(host: Host) {
  return queryOptions({
    queryKey: qk.repositories.list(host),
    queryFn: () => unwrap(api(host).GET("/v1/repositories")),
  })
}

export function useCreateRepository() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: CreateRepositoryRequest) =>
      unwrap(api("local").POST("/v1/repositories", { body })),
    onSuccess: (repository) => cacheRow(queryClient, qk.repositories, "local", repository),
  })
}

export function useUpdateRepository() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateRepositoryRequest }) =>
      unwrap(api("local").PUT("/v1/repositories/{id}", { params: { path: { id } }, body })),
    onSuccess: (repository) => {
      cacheRow(queryClient, qk.repositories, "local", repository)
      // Goals reference repositories live and carry them inline as
      // `GoalDto.repository`, so an edit here is stale in every goal that works in
      // this one until the goals are read again. The dispatcher does the same
      // for `repository_updated`.
      void queryClient.invalidateQueries({ queryKey: qk.goals.all("local") })
      // A task with no named base has the base of its repository.
      void queryClient.invalidateQueries({ queryKey: qk.tasks.all("local") })
    },
  })
}

export function useDeleteRepository() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (id: string) =>
      unwrap(api("local").DELETE("/v1/repositories/{id}", { params: { path: { id } } })),
    onSuccess: (_result, id) => dropRow(queryClient, qk.repositories, "local", id),
  })
}

/** `GET /v1/forge/tunnel` — the webhook tunnel's switch, state and bound listener. */
export function tunnelQueryOptions() {
  return queryOptions({
    queryKey: qk.forge.tunnel("local"),
    queryFn: () => unwrap(api("local").GET("/v1/forge/tunnel")),
  })
}

/** `PUT /v1/forge/tunnel` — turn the tunnel on or off. */
export function useSetTunnel() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: SetTunnelRequest) => unwrap(api("local").PUT("/v1/forge/tunnel", { body })),
    onSuccess: (tunnel) => queryClient.setQueryData(qk.forge.tunnel("local"), tunnel),
  })
}

/**
 * `POST /v1/forge/detect` — the forge a checkout's remote is on, read ahead
 * of registering it. A one-shot probe, not a cached read: no query key backs
 * it.
 */
export function useDetectForge() {
  return useMutation({
    mutationFn: (body: DetectForgeRequest) =>
      unwrap(api("local").POST("/v1/forge/detect", { body })),
  })
}
