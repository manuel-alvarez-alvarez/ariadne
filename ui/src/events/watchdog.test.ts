import { QueryClient } from "@tanstack/react-query"
import { expect, it } from "vitest"
import type { DomainEvent } from "@/api"
import { dispatchDomainEvent } from "./dispatch"

it.each([
  "watchdog_updated",
  "watchdog_incident",
  "watchdog_notes_updated",
  "watchdog_mutes_updated",
] as const)("%s refreshes watchdog data on the emitting host only", (event) => {
  const client = new QueryClient()
  const local = ["local", "watchdog", "detail", "setting"]
  const remote = ["box", "watchdog", "detail", "setting"]
  client.setQueryData(local, {})
  client.setQueryData(remote, {})
  dispatchDomainEvent(client, "local", { event, data: {} } as DomainEvent)
  expect(client.getQueryState(local)?.isInvalidated).toBe(true)
  expect(client.getQueryState(remote)?.isInvalidated).toBe(false)
})
