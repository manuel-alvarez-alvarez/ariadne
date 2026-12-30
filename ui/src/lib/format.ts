/**
 * How a value is spelled for the screen.
 *
 * Everything here is app-wide vocabulary rather than any one feature's: an id
 * is shortened the same way on the board and in a panel, a timestamp reads the
 * same in a table and in a tooltip, and a seat is called the same thing in the
 * profiles table and the session lists. Written per feature, these drifted;
 * written once, they cannot.
 *
 * Formatting only, and pure. *Which* form a screen shows, when it re-renders
 * and where the exact stamp hangs off it is one decision made once, in
 * {@link import("@/components/when").When}.
 */

import { type ClassValue, clsx } from "clsx"
import { twMerge } from "tailwind-merge"

import { ApiError, HTTP_ERROR_CODE, type Seat, type TokenUsage } from "@/api"

/**
 * The language every formatted value is spelled in, pinned rather than taken
 * from the system: these strings sit in the middle of English sentences
 * ("updated 3 minutes ago", "16 Aug 2026, 14:03"), and a machine set to another
 * language would produce half-translated lines.
 */
const LOCALE = "en"

/** Tailwind class lists composed and de-conflicted; what every component builds its `className` with. */
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs))
}

// ── Counts ────────────────────────────────────────────────────────────────

/**
 * "1 task", "3 tasks" — the count and its noun, agreeing.
 *
 * The regular `-s` plural is the default because almost every noun this app
 * counts takes it: tasks, items, verdicts, profiles. The one that does not —
 * "repositories" — passes its plural in.
 */
export function plural(count: number, noun: string, many = `${noun}s`): string {
  return `${count} ${count === 1 ? noun : many}`
}

// ── Tokens ────────────────────────────────────────────────────────────────

/**
 * Token counts run to eight digits and beyond, and every surface that shows
 * one is a table cell, a lane header or a 48rem panel column: `1234567` is
 * both unreadable and wider than the space it has. A figure keeps three
 * digits of the count — `1.2k`, `45k`, `1.2M`, `1.2G`, `1.5T` — which is as
 * much as a reader compares by.
 *
 * The decimal only appears while it says something. It separates `1.2k` from
 * `9.9k`, where a tenth is a tenth of the whole figure; above ten of a unit it
 * is noise, so `45k` and `12M` carry none. A round figure drops it too — `2k`,
 * not the `2.0k` whose zero every row would have to be read past.
 *
 * Rounding is half away from zero at whatever precision is being shown, and it
 * carries into the next band as it reaches it: 9,950 is `10k` and not the
 * `10.0k` the band below would spell, 999,500 is `1M` and not `1000k`,
 * 999,500,000 is `1G`.
 *
 * `T` is the last band, and a count that outgrows it grows a digit instead:
 * there is no unit above it to carry into, so 1,234 trillion is `1234T` — the
 * one figure wider than three digits, and one nothing here will ever reach.
 *
 * Character for character what the CLI's own `tokens` prints (see
 * `crates/ariadne-cli/src/output.rs`): the same count has to read the same in
 * a terminal and on a screen, or the two look like they disagree about a
 * number neither of them is wrong about.
 */
export function formatTokens(count: number): string {
  const total = Math.max(0, Math.round(count))
  if (total < 1_000) return String(total)
  for (const [unit, suffix] of BANDS) {
    // Each band is rounded at its own precision *before* it is accepted, so a
    // count that rounds out of one is spelled by the next: 9,950 rounds to ten
    // thousand and falls through to the whole-k band, 999,500 to the M one.
    const tenths = Math.round(total / (unit / 10)) / 10
    if (tenths < 10) return `${decimal(tenths)}${suffix}`
    const whole = Math.round(total / unit)
    if (whole < 1_000) return `${whole}${suffix}`
  }
  // Nothing is counted in more than trillions, so the top band has no ceiling:
  // a figure past `999T` grows a digit rather than reaching for a unit that
  // does not exist.
  return `${Math.round(total / TRILLION)}T`
}

const TRILLION = 1_000_000_000_000

/**
 * The bands a count is spelled in, smallest first: how much of it a unit is
 * worth, and the letter that says so. Four of them because an agent fleet's
 * lifetime total passes a billion tokens, and a figure that stopped at `M`
 * would spell it as five digits of `M` in a column sized for three.
 */
const BANDS: [number, string][] = [
  [1_000, "k"],
  [1_000_000, "M"],
  [1_000_000_000, "G"],
  [TRILLION, "T"],
]

/** One decimal place, and none at all where it is a zero: `1.2`, `2`. */
function decimal(value: number): string {
  return value.toFixed(1).replace(/\.0$/, "")
}

/**
 * What share of the input the cache served, to one decimal place: `89.1%`.
 *
 * Cached input counts cache reads only. A cache write is a token the model
 * read for the first time, so it stays in the input and is not a hit.
 *
 * The raw pair of counts buries the one thing a reader wants from them: the
 * two are eight digits long and a hundred thousand apart, and telling 89.1%
 * from 92% by eye off `1,234,567` and `1,100,000` is arithmetic, not reading.
 * The percent does the arithmetic.
 *
 * One decimal, because a cache that reads most of the input sits close to the
 * top, and a whole percent hides a share that moved from 89.8% to 89.2%.
 *
 * An input of zero is `0.0%` rather than a dash or a blank. Nothing was sent, so
 * nothing was cached — that is an answer, and a figure that comes and goes as
 * a run starts up is harder to read than one that says zero. The clamp is for
 * a daemon that ever reported more cached than input: a share above 100% would
 * be this function repeating a bad number rather than spelling a share.
 *
 * The same rule as the CLI's own share (see `crates/ariadne-cli/src/output.rs`):
 * the same usage has to read the same in a terminal and on a screen, or the
 * two look like they disagree about a number neither of them is wrong about.
 */
export function cachedShare({ input_tokens, cached_input_tokens }: TokenUsage): string {
  if (input_tokens <= 0) return "0.0%"
  // Tenths of a percent, rounded from an exact integer numerator.
  const tenths = Math.round((cached_input_tokens * 1000) / input_tokens)
  return `${(Math.min(1000, Math.max(0, tenths)) / 10).toFixed(1)}%`
}

/**
 * The cost of a spend: `$1.42`, or `~$1.42` where a part of it is an
 * estimate. `null` where the daemon has no cost, so that an empty cost shows
 * no figure and no zero.
 *
 * `<$0.01` below one cent, cents under a thousand dollars, then the units of
 * {@link formatTokens}: `$1.2k`. From a thousand trillion it counts whole
 * `T`, every digit. Character for character what the CLI's own `cost` prints
 * for the amount (see `crates/ariadne-console/src/usage.rs`). The check is for
 * a number, since a host on an earlier daemon sends no cost at all.
 */
export function formatCost({ cost_usd, cost_estimated }: TokenUsage): string | null {
  if (typeof cost_usd !== "number") return null
  const figure = formatAmount(cost_usd)
  return cost_estimated ? `~${figure}` : figure
}

function formatAmount(usd: number): string {
  if (usd > 0 && usd < 0.01) return "<$0.01"
  const cents = Math.max(0, Math.round(usd * 100))
  if (cents < 100_000) return `$${Math.floor(cents / 100)}.${String(cents % 100).padStart(2, "0")}`
  if (usd < 1e15) return `$${formatTokens(Math.round(usd))}`
  // A `BigInt` keeps every digit, where a number this large turns to `1e+21`.
  return `$${BigInt(Math.round(usd / TRILLION))}T`
}

// ── Identifiers ───────────────────────────────────────────────────────────

/**
 * Ids are 26-character ULIDs: unreadable in full, but the tail is enough to
 * tell two of them apart. The full id always stays one hint or one copy away
 * wherever this is shown — see {@link import("@/components/copyable-id").CopyableId}.
 */
export function shortId(id: string): string {
  return id.length <= 10 ? id : `…${id.slice(-8)}`
}

/** Git object ids are shown the way git shows them. */
export function shortSha(sha: string): string {
  return sha.slice(0, 10)
}

/** How much of a separator-less value is worth keeping, as in {@link shortId}. */
const TAIL_CHARS = 8

/**
 * Splits a value into the part that may be truncated and the part that must
 * survive. The two concatenated are always the value itself, so a renderer can
 * shrink the head and still show the whole thing when there is room.
 *
 * Cutting the end is the browser's default and the right one for most things.
 * It is the wrong one for values whose *tail* is what identifies them — a
 * worktree path ends in the task's own directory, a branch ends in the tail of
 * the task id — so an ellipsis at the end keeps the part no one can read and
 * drops the part a person recognises.
 */
export function middleTruncate(value: string): { head: string; tail: string } {
  const cut = value.lastIndexOf("/")
  // The last segment is only a name worth keeping whole while it is the
  // *smaller* part: `~/.ariadne/worktrees/<goal>/<task>-eng` ends in a name,
  // while a value that is mostly its own last segment — `feature/<a long
  // branch name>` — would lose that segment's tail to the split, which is the
  // half that tells two of them apart. It falls through to the character
  // split below instead.
  if (cut > 0 && cut < value.length - 1 && value.length - cut <= cut) {
    return { head: value.slice(0, cut), tail: value.slice(cut) }
  }
  if (value.length <= TAIL_CHARS) return { head: value, tail: "" }
  return { head: value.slice(0, -TAIL_CHARS), tail: value.slice(-TAIL_CHARS) }
}

/**
 * The last segment of a repository's checkout path — `ariadne` from
 * `/home/me/dev/ariadne` — which is what a reader recognises a repository by,
 * where the full path is only worth showing on hover.
 *
 * Not Node's `path`: this runs in the browser, and a trailing slash is the one
 * shape a plain `lastIndexOf` split would get wrong, so it is stripped first.
 */
export function folderName(path: string): string {
  const trimmed = path.endsWith("/") ? path.slice(0, -1) : path
  const cut = trimmed.lastIndexOf("/")
  return cut < 0 ? trimmed : trimmed.slice(cut + 1)
}

// ── The daemon's vocabulary ───────────────────────────────────────────────

/**
 * A total record over the generated enum, so a new seat in the daemon fails
 * to compile here until it is given a name.
 */
export const SEAT_LABELS: Record<Seat, string> = {
  agent: "Agent",
  orchestrator: "Orchestrator",
  reviewer: "Reviewer",
  keeper: "Keeper",
  explainer: "Explainer",
}

// ── Failures ──────────────────────────────────────────────────────────────

/**
 * What to put in front of the user when a call fails.
 *
 * The daemon's error code is what its docs and the CLI talk about, so it is
 * shown alongside the message rather than swallowed — except for the two codes
 * that say nothing a reader could look up: a request that never reached the
 * daemon, and a non-2xx that carried no envelope.
 */
export function describeError(error: unknown): string {
  if (!ApiError.is(error)) return error instanceof Error ? error.message : String(error)
  return error.isNetworkError || error.code === HTTP_ERROR_CODE
    ? error.message
    : `${error.message} (${error.code})`
}

// ── Time ──────────────────────────────────────────────────────────────────

// The daemon stamps everything with RFC 3339 in UTC; the user reads it in
// their own zone. Anything unparsable is passed through as-is rather than
// rendered as "Invalid Date". The time zone comes from the system, which is
// the part of the reader's locale that matters here; the language does not —
// see LOCALE at the top of the file.

/** What a nullish timestamp renders as, so a column never goes blank. */
const NONE = "—"

const ABSOLUTE = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium", timeStyle: "short" })

const RELATIVE = new Intl.RelativeTimeFormat(LOCALE, { numeric: "auto" })

/** Units of the "3 hours ago" form, largest first, in seconds. */
const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 24 * 3600],
  ["month", 30 * 24 * 3600],
  ["day", 24 * 3600],
  ["hour", 3600],
  ["minute", 60],
]

function parseDate(iso: string): Date | null {
  const date = new Date(iso)
  return Number.isNaN(date.getTime()) ? null : date
}

/** `16 Aug 2026, 14:03` — the full stamp, for tooltips and metadata tables. */
export function formatAbsolute(iso: string | null | undefined): string {
  if (!iso) return NONE
  const date = parseDate(iso)
  return date ? ABSOLUTE.format(date) : iso
}

/** `08:30:15` — the time of day on the 24-hour clock, the way a console's lines read it. */
export function formatClock(iso: string): string {
  const date = parseDate(iso)
  if (!date) return iso
  return [date.getHours(), date.getMinutes(), date.getSeconds()]
    .map((part) => String(part).padStart(2, "0"))
    .join(":")
}

/** `3 minutes ago` — the glanceable form; the absolute stamp is the hint behind it. */
export function formatRelative(iso: string, now: number = Date.now()): string {
  const date = parseDate(iso)
  if (!date) return iso
  const seconds = (date.getTime() - now) / 1000
  for (const [unit, size] of UNITS) {
    if (Math.abs(seconds) >= size) return RELATIVE.format(Math.round(seconds / size), unit)
  }
  return RELATIVE.format(Math.round(seconds), "second")
}

/**
 * Compact age, e.g. `12s`, `4m`, `3h`, `2d` — the tabular form, where the
 * label next to it ("Last activity", "Started") already says what it is, so it
 * carries no "ago" suffix. Nothing renders this itself:
 * {@link import("@/components/when").When} does, with `format="age"`.
 */
export function formatAge(iso: string | null | undefined, now: number): string {
  if (!iso) return NONE
  const date = parseDate(iso)
  if (!date) return iso
  return formatDuration((now - date.getTime()) / 1000)
}

/**
 * A span of seconds in the same compact form, for durations that are not the
 * age of a timestamp (the daemon's uptime).
 *
 * Every unit is floored, never rounded: 89 seconds is "1m", not the "2m" a
 * rounding step would jump to a second early.
 */
export function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds))
  if (total < 60) return `${total}s`
  const minutes = Math.floor(total / 60)
  if (minutes < 60) return `${minutes}m`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours}h`
  return `${Math.floor(hours / 24)}d`
}
