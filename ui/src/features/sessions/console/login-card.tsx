/**
 * The login card of a session whose agent waits for a login (desktop-app,
 * "Login card of the console"): the methods the agent offers, a retry, and why the last try failed.
 *
 * An agent method is a request to the daemon. A terminal method is the user's
 * to run on the session's host, so the card shows its command and runs
 * nothing.
 */

import { useMutation, useQuery } from "@tanstack/react-query"
import { KeyRoundIcon } from "lucide-react"

import { api, type Host, qk, type TrajectorySnapshotDto, unwrap } from "@/api"
import { CodeBlock } from "@/components/code-block"
import { HostLabel } from "@/components/host-label"
import { Button } from "@/components/ui/button"
import { describeError } from "@/lib/format"

type Login = NonNullable<TrajectorySnapshotDto["session"]["login"]>

/**
 * Why the agent waits, from the newest `session.login_required` event: the
 * session state carries the methods alone. A failed login records a new one.
 */
function useLoginReason(host: Host, sessionId: string): string | undefined {
  const query = { session: sessionId, order: "desc", limit: 50 } as const
  const events = useQuery({
    queryKey: qk.agentEvents.list(host, query),
    queryFn: () => unwrap(api(host).GET("/v1/events", { params: { query } })),
  })
  const newest = events.data?.find(
    (event) => event.kind === "session.login_required" || event.kind === "session.login_resolved",
  )
  if (newest?.kind !== "session.login_required") return undefined
  const { reason } = (newest.payload ?? {}) as { reason?: unknown }
  return typeof reason === "string" ? reason : undefined
}

export function LoginCard({
  host,
  sessionId,
  sessionHost,
  login,
}: {
  /** The daemon the request goes to. */
  host: Host
  sessionId: string
  /** The host that runs the session: where a terminal command is run. */
  sessionHost: Host
  login: Login
}) {
  const reason = useLoginReason(host, sessionId)
  const request = useMutation({
    mutationFn: (methodId: string | null) =>
      unwrap(
        api(host).POST("/v1/sessions/{id}/console/login", {
          params: { path: { id: sessionId } },
          body: { method_id: methodId },
        }),
      ),
  })
  return (
    <section
      aria-label="Agent login"
      className="flex max-h-[60%] shrink-0 flex-col gap-2 overflow-y-auto border-t bg-muted/30 p-3 font-sans text-sm"
    >
      <p className="flex items-center gap-2 font-medium">
        <KeyRoundIcon aria-hidden className="size-4 text-status-warn-fg" />
        The agent needs you to log in
      </p>
      {reason ? (
        <p role="status" className="break-words text-muted-foreground">
          {reason}
        </p>
      ) : null}
      <ul className="flex flex-col gap-2">
        {login.methods.map((method) => (
          <li key={method.id} className="flex flex-col gap-1 rounded-md border bg-background p-2">
            <div className="flex flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 break-words font-medium">{method.name}</span>
              {method.kind === "agent" ? (
                <Button
                  type="button"
                  size="sm"
                  aria-label={`Log in with ${method.name}`}
                  disabled={request.isPending}
                  onClick={() => request.mutate(method.id)}
                >
                  Log in
                </Button>
              ) : null}
            </div>
            {method.description ? (
              <p className="break-words text-muted-foreground">{method.description}</p>
            ) : null}
            {method.kind === "terminal" ? (
              <>
                <p className="flex flex-wrap items-center gap-1">
                  Run this command on host <HostLabel host={sessionHost} />. Then select Retry.
                </p>
                {method.command ? <CodeBlock code={method.command} caption="command" /> : null}
              </>
            ) : null}
          </li>
        ))}
      </ul>
      {request.error ? (
        <p role="alert" className="break-words text-status-danger-fg">
          Could not log in: {describeError(request.error)}
        </p>
      ) : null}
      <div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={request.isPending}
          onClick={() => request.mutate(null)}
        >
          Retry
        </Button>
      </div>
    </section>
  )
}
