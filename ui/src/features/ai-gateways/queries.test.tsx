// @vitest-environment jsdom

/** The data layer of the AI gateways: what each read and write sends, and what it leaves cached. */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, renderHook } from "@testing-library/react"
import type { ReactNode } from "react"
import { beforeEach, expect, it } from "vitest"

import { type AiGatewayDto, qk } from "@/api"
import { daemonFetch, errorResponse, jsonResponse } from "@/test/harness"
import {
  aiGatewayModelsQueryOptions,
  aiGatewaysQueryOptions,
  useCreateAiGateway,
  useDeleteAiGateway,
  useSetCodingModels,
  useUpdateAiGateway,
} from "./queries"

const GATEWAY: AiGatewayDto = {
  name: "omlx",
  base_url: "http://127.0.0.1:8000/v1",
  api_key_set: true,
  coding_models: [],
  created_at: "2026-12-28T00:00:00Z",
  updated_at: "2026-12-28T00:00:00Z",
}
const LIST = qk.aiGateways.list("local")
const DETAIL = qk.aiGateways.detail("local", "omlx")
const MODELS = qk.aiGateways.models("local", "omlx")
/** `GET /v1/models`, which holds a row for each coding model. */
const CATALOG = qk.models.list("local")

let requests: { method: string; path: string; body: unknown }[] = []
let queryClient: QueryClient

function stubDaemon(answer: () => Response) {
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const raw = await request.text()
    requests.push({
      method: request.method,
      path: new URL(request.url).pathname,
      body: raw.length > 0 ? JSON.parse(raw) : null,
    })
    return answer()
  })
}

function wrapper({ children }: { children: ReactNode }) {
  return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
}

function stale(key: readonly unknown[]): boolean | undefined {
  return queryClient.getQueryState(key)?.isInvalidated
}

beforeEach(() => {
  requests = []
  queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
})

it("reads the gateways and the models of one gateway", async () => {
  stubDaemon(() => jsonResponse([GATEWAY]))
  expect(await queryClient.fetchQuery(aiGatewaysQueryOptions())).toEqual([GATEWAY])

  const models = [{ id: "d3-ultra", model_type: "decision", decision: true, details: {} }]
  stubDaemon(() => jsonResponse({ items: models }))
  expect(await queryClient.fetchQuery(aiGatewayModelsQueryOptions("omlx"))).toEqual(models)
  expect(queryClient.getQueryData(MODELS)).toEqual(models)
  expect(requests.map((request) => request.path)).toEqual([
    "/v1/ai-gateways",
    "/v1/ai-gateways/omlx/models",
  ])
})

it("gives the reason of a gateway that does not answer", async () => {
  stubDaemon(() => errorResponse(502, "ai_gateway_unreachable", "AI gateway omlx: refused"))
  await expect(queryClient.fetchQuery(aiGatewayModelsQueryOptions("omlx"))).rejects.toMatchObject({
    code: "ai_gateway_unreachable",
    message: "AI gateway omlx: refused",
  })
})

it("caches a created gateway and rereads the list", async () => {
  stubDaemon(() => jsonResponse(GATEWAY, 201))
  queryClient.setQueryData(LIST, [])
  const { result } = renderHook(() => useCreateAiGateway(), { wrapper })
  const body = { name: "omlx", base_url: GATEWAY.base_url, api_key: "s3cret" }
  await act(() => result.current.mutateAsync(body))
  expect(requests).toEqual([{ method: "POST", path: "/v1/ai-gateways", body }])
  expect(queryClient.getQueryData(DETAIL)).toEqual(GATEWAY)
  expect(stale(LIST)).toBe(true)
})

it("replaces a gateway with no key in the body, and rereads its models", async () => {
  stubDaemon(() => jsonResponse(GATEWAY))
  queryClient.setQueryData(LIST, [])
  queryClient.setQueryData(MODELS, [])
  const { result } = renderHook(() => useUpdateAiGateway(), { wrapper })
  const body = { base_url: GATEWAY.base_url }
  await act(() => result.current.mutateAsync({ name: "omlx", body }))
  expect(requests).toEqual([{ method: "PUT", path: "/v1/ai-gateways/omlx", body }])
  expect(queryClient.getQueryData(DETAIL)).toEqual(GATEWAY)
  expect(stale(LIST)).toBe(true)
  expect(stale(MODELS)).toBe(true)
})

it("writes the coding models, and rereads the model catalog", async () => {
  const written = { ...GATEWAY, coding_models: ["qwen"] }
  stubDaemon(() => jsonResponse(written))
  queryClient.setQueryData(LIST, [GATEWAY])
  queryClient.setQueryData(CATALOG, [])
  const { result } = renderHook(() => useSetCodingModels("omlx"), { wrapper })
  await act(() => result.current.mutateAsync(["qwen"]))
  expect(queryClient.getQueryData(LIST)).toEqual([written])
  expect(stale(CATALOG)).toBe(true)
})

it("drops a deleted gateway and its models", async () => {
  stubDaemon(() => new Response(null, { status: 204 }))
  queryClient.setQueryData(CATALOG, [])
  queryClient.setQueryData(LIST, [GATEWAY])
  queryClient.setQueryData(DETAIL, GATEWAY)
  queryClient.setQueryData(MODELS, [])
  const { result } = renderHook(() => useDeleteAiGateway(), { wrapper })
  await act(() => result.current.mutateAsync("omlx"))
  expect(requests).toEqual([{ method: "DELETE", path: "/v1/ai-gateways/omlx", body: null }])
  expect(queryClient.getQueryData(DETAIL)).toBeUndefined()
  expect(queryClient.getQueryData(MODELS)).toBeUndefined()
  expect(stale(LIST)).toBe(true)
  expect(stale(CATALOG)).toBe(true)
})
