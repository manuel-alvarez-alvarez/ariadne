import { type Host, LOCAL_HOST } from "./client"

/**
 * The host a task or session runs on, as the app names it.
 *
 * A daemon names the run host of a row it lists: `local` for itself, else the
 * name of one of its hosts. Read from `local`, that name is the app's own.
 * Read from a named host, `local` is that host. A name another daemon gives
 * is not the app's to resolve, so the row stays on the host that listed it.
 */
export function runHostOf(readHost: Host, host: string | null | undefined): Host {
  if (!host || host === LOCAL_HOST) return readHost
  return readHost === LOCAL_HOST ? host : readHost
}

/** A row and the host it runs on. */
export type RunHostRow<T> = T & { runHost: Host }
