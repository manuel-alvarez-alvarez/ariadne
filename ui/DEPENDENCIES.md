# Dependencies of `ui/`

Read this before you change a dependency, an override or the audit allowlist of
`ui/` or `ui/dashboard/`.

## The audit

The bar is `npm run check:audit` exiting 0. It wraps `npm audit
--audit-level=high` and passes only when each high or critical finding has its
advisory id in the `ALLOWLIST` of
[`scripts/check-audit.mjs`](scripts/check-audit.mjs). Each entry there has the
id, the package, the reason and the date. Add one only where no fixed version
exists. `ui/dashboard/` has its own copy of the script.

The one entry is `picomatch` (GHSA-fc5q-39xc-vjpf). Narrow or drop it when
`picomatch` ships a fix.

## Overrides of `ui/package.json`

`overrides` forces a transitive dependency past an advisory that a direct
dependency cannot clear. Pin each to the lowest release that does.

| Override | Why |
| --- | --- |
| `@modelcontextprotocol/sdk` | pulled in by `shadcn`'s own MCP server; GHSA-6qxp-vccf-f47h |
| `@ts-morph/common` | its `minimatch`, pulled in by `shadcn`'s own `ts-morph`; GHSA-g3hv-75wg-m249, fixed in 11.0.9 |
| `brace-expansion` | pulled in at two different majors, by `shadcn` and by `shadcn`'s own `ts-morph`; GHSA-q2hr-2g5m-vwhr, GHSA-qhr7-859c-m2p7, GHSA-6j4f-fj2g-mc7p |
| `fast-uri` | pulled in by `@redocly/openapi-core`, itself pulled in by `openapi-typescript`; six GHSA ids, all fixed in 3.1.8 |
| `js-yaml` | pulled in by the same `@redocly/openapi-core`; GHSA-2883-xcg3-v3hh |
| `proxy-addr` | pulled in by `shadcn`'s own MCP server; GHSA-jqcg-44mw-7w3h |
| `source-map-js` | pulled in by `tailwindcss`; GHSA-68fv-2mgg-jv7q |
| `undici` | pulled in by `shadcn`'s own MCP server, and again by `jsdom`; six GHSA ids, all fixed in 8.12.2 |

`shadcn` stays in `dependencies`, not in `devDependencies`: `src/index.css`
imports `shadcn/tailwind.css`, so it is a runtime dependency too.

## Overrides of `ui/dashboard/package.json`

The top-level `zod` override (`^4.6.7`) stays. The `@perses-dev/*` 0.55.1 set
needs no nested `zod` override. Two nested ones fix high advisories:

| Package | Override | Advisory IDs | Reason |
| --- | --- | --- | --- |
| `@module-federation/dts-plugin` | `undici` → `^7.30.1` | GHSA-xjj6-f33q-929c, GHSA-4qv8-2p9j-2685, GHSA-f72v-6w45-q472 | `dts-plugin` pins undici to 7.29.1; override forces 7.30.1 in that chain only; `jsdom`'s undici stays on 8.x |
| `@module-federation/dts-plugin` | `ws` → `^8.23.4` | GHSA-37g9-w4hg-h9qr, GHSA-8862-65x6-997w, GHSA-25qv-j4h4-x525 | `dts-plugin` pins ws to 8.21.3; override forces 8.23.4 or later in that chain only |
