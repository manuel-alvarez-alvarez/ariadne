# ui/dashboard/AGENTS.md

`ui/dashboard/` is the Perses dashboard that the Dashboards screen
(`ui/src/routes/dashboards.tsx`) opens in an iframe. It is an npm package of its
own, on React 18 and `@tanstack/react-query` v4, because
[`@perses-dev/dashboards`](https://www.npmjs.com/package/@perses-dev/dashboards)
and its plugins peer-depend on those. It shares no code with `ui/`: its calls to
the daemon are in `src/dashboard-client.ts`.

Run `npx vitest run <path>`, `npx biome check <paths>`, `npm run typecheck`,
`npm run check:unused` and `npm run check:audit` from inside this folder. Its
overrides are in [`../DEPENDENCIES.md`](../DEPENDENCIES.md).

## Build

`npm run build` in `ui/` builds the app first and this package second, into
`ui/dist/dashboard`. Keep that order: Vite empties `dist` for the app. In
development, the dev server of `ui/` (port 1420) proxies `/dashboard` to this one
(port 1421), so the iframe is same-origin in both.

`ui/biome.json` excludes this package as `"!dashboard"`. Do not write
`"!dashboard/**"`: Biome then matches nothing, and the second root `biome.json`
is a configuration error.

## Theme

`src/theme.ts` extends Perses's theme and leaves the series colours to the Perses
palette. When a colour or the radius in `ui/src/index.css` changes, change the
same value in `theme-tokens.ts` as sRGB: `theme.test.ts` names the token that
differs. Keep the alpha of the dark border and input.

## Messages from the host

- The iframe opens on
  `?daemon=<url>&host=<name|all>&dashboard=<name>&theme=<light|dark>`.
- The host posts `{type: "theme", theme}` on each theme change after the first
  paint.
- The host posts `{type: "reload"}` when the `updated_at` of the dashboard moves.
  The package reads the dashboard again and does not reload the document.
- `ViewDashboard` reads its document once, as the initial value of its store. So
  each load bumps `key={version}` to mount it again. Do not pass a new document
  as a prop alone.

## Perses workarounds

`postinstall` applies `patches/` with `patch-package`. Run `npm ci` and restart
the dev server after a patch changes.

| Patch | Why |
| --- | --- |
| `@perses-dev/components` | `formatValue` answers "No data" for a `NaN` in every panel (`dashboards`; `src/format-value.test.ts`). It also keeps the sample times of a calendar series (`src/time-series-values.test.ts`). |
| `@perses-dev/timeseries-chart-plugin` | The stacked bar tooltip of a calendar series has the date and time (`src/bar-tooltip.test.tsx`). |
| `@perses-dev/logs-table-plugin` | Adds `ansiColors.css`, which the published package imports and does not ship. Drop it once a release ships the file. |

- `calendar-periods.ts` replaces the `rangeQuery` of a query marked
  `calendarPeriods`, because the Prometheus plugin aligns a range to whole steps
  with the sign of the time zone turned round. It marks each series of the
  answer, and the two calendar patches act only on a marked series.
- `test.server.deps.inline` in `vite.config.ts` names `@perses-dev/`: the packages
  are ESM that import CommonJS and extensionless paths, which Node rejects.
- `resolve.alias` there points `mdi-material-ui/<Icon>` at the package's `esm/`
  copy. Without it an icon arrives as an object and React fails with error 130.
  **Tests do not see this failure; only a browser does.**
- Import `@perses-dev/components` by a deep path in a test. Its barrel needs raw
  `.css` files that only the Vite build reads.
- No `@perses-dev/*` package needs a peer dependency override. Put a package that
  only a Perses peer needs in the `PEER_ONLY` set of `scripts/check-unused.mjs`.

## Tests

Test the glue: the query string, the host messages, the datasource lookup and the
load and save calls, each with a stubbed `fetch`. `page.test.tsx` mocks
`ViewDashboard`, which is too heavy for jsdom, and proves how `page.tsx` mounts
it, a remount under React's StrictMode included.
