/**
 * The agents screen's reads and writes.
 *
 * `GET /v1/agents` answers with every registry agent at once — the daemon
 * takes no filters and there is no per-agent endpoint to read — so there is a
 * single list key here and no detail keys under it.
 *
 * Nothing on the stream carries an agent config: there is no
 * `agent_config_updated` event, so unlike profiles or repositories this list
 * is only ever moved by a write below. That makes patching the list in
 * `onSuccess` the point rather than a nicety — the flag `PUT` answers with
 * the whole updated config, so the row is correct before the refetch lands.
 *
 * The refresh below carries no such answer to patch with: it hands back the
 * ACP registry alone, not the agent configs or the model catalog it can also
 * move, so all three lists are only invalidated.
 */

import { queryOptions, useMutation, useQueryClient } from "@tanstack/react-query"
import { type AgentConfigDto, api, type Host, LOCAL_HOST, qk, unwrap } from "@/api"

/** `GET /v1/agents` — every registry agent's flags, current and default. */
export function agentConfigsQueryOptions(host: Host) {
  return queryOptions({
    queryKey: qk.agents.list(host),
    queryFn: () => unwrap(api(host).GET("/v1/agents")),
  })
}

/**
 * `GET /v1/acp-agents` — every discovered and configured ACP agent with its
 * cached discovery result: whether it is `ready` or `rejected`, and what it
 * can do.
 */
export function acpAgentsQueryOptions(host: Host) {
  return queryOptions({
    queryKey: qk.acpAgents.list(host),
    queryFn: () => unwrap(api(host).GET("/v1/acp-agents")),
  })
}

/**
 * `POST /v1/acp-agents/refresh` — reprobe every registry agent and replace
 * the cached discovery snapshot.
 *
 * What moves is not only the ACP registry: a rediscovered agent can change
 * the flag list `GET /v1/agents` defaults to and the catalog `GET /v1/models`
 * offers, so all three lists are invalidated rather than only the one the
 * response carries.
 */
export function useRefreshAcpAgents() {
  const queryClient = useQueryClient()
  return useMutation({
    // Every host the screen reads, each on its own daemon.
    // The other hosts go first: `local` then starts to rank the unranked
    // models that they list, so their probes must be over. It settles once
    // every host has answered, a failed one included. The ranking goes on in
    // the background, and `model_ranking_updated` brings each rank.
    mutationFn: async (hosts: readonly Host[]) => {
      const refresh = (some: readonly Host[]) =>
        Promise.allSettled(some.map((host) => unwrap(api(host).POST("/v1/acp-agents/refresh"))))
      const others = await refresh(hosts.filter((host) => host !== LOCAL_HOST))
      const local = await refresh(hosts.filter((host) => host === LOCAL_HOST))
      const failed = [...others, ...local].find((result) => result.status === "rejected")
      if (failed) throw failed.reason
    },
    onSettled: (_result, _error, hosts) => {
      for (const host of hosts) {
        void queryClient.invalidateQueries({ queryKey: qk.agents.lists(host) })
        void queryClient.invalidateQueries({ queryKey: qk.acpAgents.lists(host) })
        void queryClient.invalidateQueries({ queryKey: qk.models.lists(host) })
      }
    },
  })
}

/**
 * The install, upgrade and uninstall of a registry agent (agent-install). Each goes to
 * `local`, which syncs its agents to the other hosts.
 *
 * The answer is not written into the cache: an operation can end before its
 * `202` arrives, and the older answer would then show it running. The lists
 * are read again instead, and the write stays pending until they are.
 * `acp_agent_updated` then carries the operation to its end.
 */
function useAgentWrite(write: (id: string) => Promise<unknown>) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: write,
    onSuccess: () =>
      Promise.all(
        [qk.acpAgents, qk.agents, qk.models].map((entity) =>
          queryClient.invalidateQueries({ queryKey: entity.lists(LOCAL_HOST) }),
        ),
      ),
  })
}

/** `POST /v1/acp-agents/{id}/install` */
export function useInstallAcpAgent() {
  return useAgentWrite((id) =>
    unwrap(api(LOCAL_HOST).POST("/v1/acp-agents/{id}/install", { params: { path: { id } } })),
  )
}

/** `POST /v1/acp-agents/{id}/upgrade` */
export function useUpgradeAcpAgent() {
  return useAgentWrite((id) =>
    unwrap(api(LOCAL_HOST).POST("/v1/acp-agents/{id}/upgrade", { params: { path: { id } } })),
  )
}

/** `DELETE /v1/acp-agents/{id}/install` */
export function useUninstallAcpAgent() {
  return useAgentWrite((id) =>
    unwrap(api(LOCAL_HOST).DELETE("/v1/acp-agents/{id}/install", { params: { path: { id } } })),
  )
}

/**
 * `PUT /v1/agents/{id}` — the whole flag list, empty included.
 *
 * There is no adding to the list and no clearing sentinel: what is sent is
 * what the agent is launched with, and restoring the defaults is this same
 * call with the agent's `default_flags`.
 *
 * The write always goes to `local`, which owns the flags and pushes them to
 * the other hosts (hosts), even for an agent only a remote host reported. `hosts`
 * are the lists the screen reads: they are refetched, so a host the push has
 * not reached yet is seen to differ from `local`.
 */
export function useUpdateAgentConfig(hosts: readonly Host[]) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: ({ agentId, extraFlags }: { agentId: string; extraFlags: string[] }) =>
      unwrap(
        api(LOCAL_HOST).PUT("/v1/agents/{id}", {
          params: { path: { id: agentId } },
          body: { extra_flags: extraFlags },
        }),
      ),
    // The updated agent back into `local`'s list, in place, and a refetch of
    // every list behind it. There are no detail keys to patch, so this is not
    // `cacheRow`.
    onSuccess: (config) => {
      queryClient.setQueryData(qk.agents.list(LOCAL_HOST), (configs?: AgentConfigDto[]) =>
        configs?.map((current) => (current.agent_id === config.agent_id ? config : current)),
      )
      for (const host of hosts) {
        void queryClient.invalidateQueries({ queryKey: qk.agents.lists(host) })
      }
    },
  })
}
