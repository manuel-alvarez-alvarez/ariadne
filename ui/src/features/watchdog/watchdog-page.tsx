import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { type RefObject, useEffect, useRef, useState } from "react"
import { Link, useSearchParams } from "react-router-dom"
import { toast } from "sonner"
import { api, type Host, qk, unwrap } from "@/api"
import type { components } from "@/api/schema"
import { PageHeader } from "@/components/page-header"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import { Switch } from "@/components/ui/switch"
import { When } from "@/components/when"
import { PinPicker } from "@/features/models/pin-picker"
import { modelsQueryOptions } from "@/features/models/queries"
import { usePickedHost } from "@/hooks/use-host-filter"
import { describeError } from "@/lib/format"
import { hostOf, sessionTerminalFrom } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"

export function WatchdogPage() {
  const picked = usePickedHost()
  const client = useQueryClient()
  const [search, setSearch] = useSearchParams()
  const previousHost = useRef<Host | null>(null)
  const sessions = useRef(new Map<Host, Set<string>>())
  const incidentHost = search.get("incident") ? search.get("host") : null
  const setHostFilter = useSettingsStore((state) => state.setHostFilter)
  useEffect(() => {
    if (incidentHost) setHostFilter(incidentHost)
  }, [incidentHost, setHostFilter])
  useEffect(() => {
    const old = previousHost.current
    if (!picked) return
    previousHost.current = picked
    if (!old || old === picked || hostOf(search) !== old) return
    const session = search.get("session")
    if (!session) return
    // Until the old setting resolves, the panel's session cannot be identified.
    // Close it so a reloaded watchdog console cannot remain on the old host.
    const settingKnown = client.getQueryData(qk.watchdog.setting(old)) !== undefined
    if (settingKnown && !sessions.current.get(old)?.has(session)) return
    const next = new URLSearchParams(search)
    for (const key of ["session", "host", "tab", "focus", "incident"]) next.delete(key)
    setSearch(next, { replace: true })
  }, [client, picked, search, setSearch])
  const host = picked
  return (
    <div className="flex flex-col gap-4">
      <PageHeader title="Watchdog" />
      {host ? (
        <WatchdogHost key={host} host={host} sessions={sessions} />
      ) : (
        <Skeleton className="h-80" />
      )}
    </div>
  )
}

function WatchdogHost({
  host,
  sessions,
}: {
  host: Host
  sessions: RefObject<Map<Host, Set<string>>>
}) {
  const client = useQueryClient()
  const [search, setSearch] = useSearchParams()
  const previous = useRef<string | null>(null)
  const setting = useQuery({
    queryKey: qk.watchdog.setting(host),
    queryFn: () => unwrap(api(host).GET("/v1/watchdog")),
  })
  const models = useQuery(modelsQueryOptions(host))
  const update = useMutation({
    mutationFn: (body: {
      enabled?: boolean
      model?: string
      effort?: string | null
      held_wait_secs?: number
    }) => unwrap(api(host).PUT("/v1/watchdog", { body })),
    onSuccess: (value) => client.setQueryData(qk.watchdog.setting(host), value),
    onError: (error) =>
      toast.error("Could not change watchdog", { description: describeError(error) }),
  })
  useEffect(() => {
    const next = setting.data?.session_id ?? null
    if (next) {
      const known = sessions.current.get(host) ?? new Set<string>()
      known.add(next)
      sessions.current.set(host, known)
    }
    if (
      previous.current &&
      next &&
      previous.current !== next &&
      search.get("session") === previous.current
    ) {
      setSearch(sessionTerminalFrom("/watchdog", search, next, host).search, { replace: true })
    }
    if (next) previous.current = next
  }, [setting.data?.session_id, search, setSearch, host, sessions])
  if (setting.isPending) return <Skeleton className="h-80" />
  if (setting.isError) return <p>Could not load watchdog: {describeError(setting.error)}</p>
  const value = setting.data
  return (
    <div className="flex flex-col gap-4">
      <h2 className="text-lg font-semibold">Watchdog on {host}</h2>
      <div className="rounded-xl border p-4 flex flex-wrap items-center gap-4">
        <Switch
          aria-label="Enable watchdog"
          checked={value.enabled}
          disabled={update.isPending}
          onCheckedChange={(enabled) => update.mutate({ enabled })}
        />
        <span>{value.state}</span>
        <PinPicker
          host={host}
          model={value.model ?? ""}
          effort={value.effort ?? ""}
          models={models.data}
          label="Watchdog model"
          onChange={({ model, effort }) =>
            update.mutate({
              ...(model !== (value.model ?? "") ? { model } : {}),
              ...(effort !== (value.effort ?? "") ? { effort: effort || null } : {}),
            })
          }
        />
        {/* A daemon older than the key sends none, and takes no change of it. */}
        {value.held_wait_secs !== undefined && (
          <HeldWait
            key={value.held_wait_secs}
            secs={value.held_wait_secs}
            disabled={update.isPending}
            onSave={(held_wait_secs, refused) =>
              update.mutate({ held_wait_secs }, { onError: refused })
            }
          />
        )}
      </div>
      {value.session_id ? (
        <Link
          className="self-start rounded-lg bg-primary px-3 py-2 text-sm text-primary-foreground"
          to={sessionTerminalFrom("/watchdog", search, value.session_id, host)}
        >
          Open session
        </Link>
      ) : (
        <p>No live session: watchdog is {value.state}.</p>
      )}
      <WatchdogData host={host} />
    </div>
  )
}

/** The seconds a task may wait on a held host before it is an incident. A
 * save sends the field alone, and only when it changed. A refusal shows the
 * stored value again. */
function HeldWait({
  secs,
  disabled,
  onSave,
}: {
  secs: number
  disabled: boolean
  /** Saves `secs`, and calls `refused` when the daemon refuses it. */
  onSave: (secs: number, refused: () => void) => void
}) {
  const [draft, setDraft] = useState(String(secs))
  const save = () => {
    const next = Number(draft)
    // A refusal puts the stored value back (042 rule 100).
    if (Number.isInteger(next) && next !== secs) onSave(next, () => setDraft(String(secs)))
    else setDraft(String(secs))
  }
  return (
    <div className="flex items-center gap-2 text-sm">
      <label htmlFor="watchdog-held-wait">Held wait (s)</label>
      <Input
        id="watchdog-held-wait"
        aria-label="Held wait in seconds"
        className="w-24"
        type="number"
        min={60}
        max={86400}
        value={draft}
        disabled={disabled}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={save}
        onKeyDown={(event) => {
          if (event.key === "Enter") save()
        }}
      />
    </div>
  )
}

function WatchdogData({ host }: { host: Host }) {
  const [search] = useSearchParams()
  const [closed, setClosed] = useState(search.has("incident"))
  const incidentId = search.get("incident")
  useEffect(() => {
    if (incidentId) setClosed(true)
  }, [incidentId])
  const incidents = useQuery({
    queryKey: qk.watchdog.incidents(host, closed),
    queryFn: () =>
      unwrap(
        api(host).GET("/v1/watchdog/incidents", {
          params: { query: { limit: 10000, ...(closed ? { state: "all" } : {}) } },
        }),
      ),
  })
  const notes = useQuery({
    queryKey: qk.watchdog.notes(host),
    queryFn: () => unwrap(api(host).GET("/v1/watchdog/notes")),
  })
  const mutes = useQuery({
    queryKey: qk.watchdog.mutes(host),
    queryFn: () => unwrap(api(host).GET("/v1/watchdog/mutes")),
  })
  const client = useQueryClient()
  const clear = useMutation({
    mutationFn: (id: string) =>
      unwrap(api(host).DELETE("/v1/watchdog/mutes/{id}", { params: { path: { id } } })),
    onSuccess: () => client.invalidateQueries({ queryKey: qk.watchdog.mutes(host) }),
    onError: (error) => toast.error("Could not clear mute", { description: describeError(error) }),
  })
  const visibleIncidents = incidents.data?.incidents
    .filter((incident) => closed || incident.state !== "closed")
    .sort((a, b) => Number(a.state === "closed") - Number(b.state === "closed"))
  return (
    <div className="flex flex-col gap-4">
      <section>
        <h2>Incidents</h2>
        <Button variant="outline" onClick={() => setClosed(!closed)}>
          {closed ? "Hide closed" : "Show closed"}
        </Button>
        {visibleIncidents?.map((incident) => (
          <Incident key={incident.id} host={host} incident={incident} />
        ))}
        {visibleIncidents?.length === 0 && (
          <p>{incidents.data?.incidents.length ? "No open incidents." : "No incidents."}</p>
        )}
        {incidents.isPending && <Skeleton className="h-24" />}
        {incidents.isError && <p>Could not load incidents: {describeError(incidents.error)}</p>}
      </section>
      <section>
        <h2>Notes</h2>
        {notes.data ? (
          <Notes key={host} host={host} body={notes.data.body} />
        ) : notes.isError ? (
          <p>Could not load notes: {describeError(notes.error)}</p>
        ) : (
          <Skeleton className="h-24" />
        )}
      </section>
      <section>
        <h2>Mutes</h2>
        {mutes.data?.mutes.map((mute) => (
          <div key={mute.id} className="flex flex-wrap gap-2">
            <span className="min-w-0 break-all">
              {mute.location} — {mute.reason}
            </span>
            <Button variant="outline" onClick={() => clear.mutate(mute.id)}>
              Clear
            </Button>
          </div>
        ))}
        {mutes.data?.mutes.length === 0 && <p>No mutes.</p>}
        {mutes.isPending && <Skeleton className="h-24" />}
        {mutes.isError && <p>Could not load mutes: {describeError(mutes.error)}</p>}
      </section>
    </div>
  )
}

function Incident({
  host,
  incident,
}: {
  host: Host
  incident: components["schemas"]["IncidentDto"]
}) {
  const [search] = useSearchParams()
  const [open, setOpen] = useState(search.get("incident") === incident.id)
  const incidentId = search.get("incident")
  useEffect(() => {
    if (incidentId === incident.id) setOpen(true)
  }, [incidentId, incident.id])
  const detail = useQuery({
    queryKey: qk.watchdog.incident(host, incident.id),
    queryFn: () =>
      unwrap(
        api(host).GET("/v1/watchdog/incidents/{id}", { params: { path: { id: incident.id } } }),
      ),
    enabled: open,
  })
  return (
    <article className="rounded border p-3">
      <button className="w-full text-left break-all" type="button" onClick={() => setOpen(!open)}>
        {incident.state} · {incident.kind} · {JSON.stringify(incident.subject)} · {incident.count} ·{" "}
        {incident.disposition ?? "—"} · {incident.id} ·{" "}
        <When at={incident.first_seen_at} format="age" label="first seen" hintTabIndex={-1} />
      </button>
      {open && (
        <div>
          <pre className="whitespace-pre-wrap break-all">
            {JSON.stringify(incident.evidence, null, 2)}
          </pre>
          {detail.isPending && <Skeleton aria-label="Loading incident details" className="h-12" />}
          {detail.isError && <p>Could not load incident details: {describeError(detail.error)}</p>}
          {detail.data?.actions.map((action) => (
            <div key={action.id}>
              <p>
                {action.action} · {action.outcome} · {action.reason}
              </p>
              <pre className="whitespace-pre-wrap break-all">
                {JSON.stringify(action.arguments, null, 2)}
              </pre>
            </div>
          ))}
        </div>
      )}
    </article>
  )
}

function Notes({ host, body }: { host: Host; body: string }) {
  const [draft, setDraft] = useState<string | null>(null)
  const text = draft ?? body
  const client = useQueryClient()
  const save = useMutation({
    mutationFn: (submitted: string) =>
      unwrap(api(host).PUT("/v1/watchdog/notes", { body: { body: submitted } })),
    onSuccess: (value, submitted) => {
      client.setQueryData(qk.watchdog.notes(host), value)
      setDraft((current) => (current === submitted ? null : current))
    },
    onError: (error) => toast.error("Could not save notes", { description: describeError(error) }),
  })
  return (
    <div>
      <textarea
        aria-label="Watchdog notes"
        value={text}
        onChange={(event) => setDraft(event.target.value)}
        className="w-full rounded border p-2"
      />
      <Button disabled={save.isPending} onClick={() => save.mutate(text)}>
        Save notes
      </Button>
    </div>
  )
}
