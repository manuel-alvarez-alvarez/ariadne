/**
 * The AI gateways (ai-gateways): the settings daemon's rows, which it pushes to every
 * host, and the models each gateway lists now.
 */

import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
  type AiGatewayDto,
  type AiGatewayModelDto,
  api,
  type CreateAiGatewayRequest,
  cacheRow,
  type DecisionModelDto,
  dropRow,
  LOCAL_HOST,
  qk,
  type UpdateAiGatewayRequest,
  unwrap,
} from "@/api"

/** Every gateway. One unfiltered list: the daemon takes no filters. */
export function aiGatewaysQueryOptions() {
  return queryOptions({
    queryKey: qk.aiGateways.list(LOCAL_HOST),
    queryFn: () => unwrap(api(LOCAL_HOST).GET("/v1/ai-gateways")),
  })
}

/**
 * What gateway `name` lists, read from the gateway itself. One that does not
 * answer is a 502 `ai_gateway_unreachable` with the reason.
 */
export function aiGatewayModelsQueryOptions(name: string) {
  return queryOptions({
    queryKey: qk.aiGateways.models(LOCAL_HOST, name),
    queryFn: async (): Promise<AiGatewayModelDto[]> => {
      const { items } = await unwrap(
        api(LOCAL_HOST).GET("/v1/ai-gateways/{name}/models", { params: { path: { name } } }),
      )
      return items
    },
  })
}

/** The models of gateway `name`, for the header of its section and its table. */
export function useAiGatewayModels(name: string) {
  return useQuery({
    ...aiGatewayModelsQueryOptions(name),
    // No event follows the gateway's own list, so each opening reads it again.
    staleTime: 0,
    retry: false,
  })
}

export function useCreateAiGateway() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: CreateAiGatewayRequest): Promise<AiGatewayDto> =>
      unwrap(api(LOCAL_HOST).POST("/v1/ai-gateways", { body })),
    onSuccess: (gateway) => cacheRow(queryClient, qk.aiGateways, LOCAL_HOST, gateway),
  })
}

/**
 * Writes the whole gateway. Leave `api_key` out to keep the stored key, and
 * send `""` to clear it.
 */
export function useUpdateAiGateway() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: ({
      name,
      body,
    }: {
      name: string
      body: UpdateAiGatewayRequest
    }): Promise<AiGatewayDto> =>
      unwrap(api(LOCAL_HOST).PUT("/v1/ai-gateways/{name}", { params: { path: { name } }, body })),
    onSuccess: (gateway) => {
      cacheRow(queryClient, qk.aiGateways, LOCAL_HOST, gateway)
      // Another address or key lists other models.
      void queryClient.invalidateQueries({
        queryKey: qk.aiGateways.models(LOCAL_HOST, gateway.name),
      })
    },
  })
}

export function useDeleteAiGateway() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (name: string) =>
      unwrap(api(LOCAL_HOST).DELETE("/v1/ai-gateways/{name}", { params: { path: { name } } })),
    onSuccess: (_result, name) => {
      dropRow(queryClient, qk.aiGateways, LOCAL_HOST, name)
      void queryClient.invalidateQueries({ queryKey: qk.models.lists(LOCAL_HOST) })
    },
  })
}

/**
 * Writes the whole list of the coding models of gateway `name`. The answer goes
 * into the cached list at once, so the next write starts from it.
 */
export function useSetCodingModels(name: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (models: string[]): Promise<AiGatewayDto> =>
      unwrap(
        api(LOCAL_HOST).PUT("/v1/ai-gateways/{name}/coding-models", {
          params: { path: { name } },
          body: { models },
        }),
      ),
    onSuccess: (gateway) => {
      queryClient.setQueryData<AiGatewayDto[]>(qk.aiGateways.list(LOCAL_HOST), (rows) =>
        rows?.map((row) => (row.name === gateway.name ? gateway : row)),
      )
      cacheRow(queryClient, qk.aiGateways, LOCAL_HOST, gateway)
      // The catalog holds a row for each coding model.
      void queryClient.invalidateQueries({ queryKey: qk.models.lists(LOCAL_HOST) })
    },
  })
}

export function decisionModelQueryOptions() {
  return queryOptions({
    queryKey: qk.aiGateways.defaultModel(LOCAL_HOST),
    queryFn: () => unwrap(api(LOCAL_HOST).GET("/v1/decision-model")),
  })
}

export function useUpdateDecisionModel() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: DecisionModelDto) =>
      unwrap(api(LOCAL_HOST).PUT("/v1/decision-model", { body })),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: qk.aiGateways.defaultModel(LOCAL_HOST) }),
  })
}
