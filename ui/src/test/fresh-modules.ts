/**
 * Runs before `setup.ts`, so each test file starts on source modules that
 * nothing has evaluated yet.
 *
 * The suite runs with `isolate: false`: a worker keeps its Node.js module
 * cache — `react`, `lucide-react`, the DOM libraries — from one test file to
 * the next, instead of every file paying to load them again. Vitest still
 * hands each file its own environment. What a file must not inherit is the
 * *app's* state: the zustand stores, the host registry, the query client
 * defaults, a module-level `EventSource` reference. Those live in `src/`, which
 * Vitest loads through its own module registry, and this empties that registry.
 */

import { vi } from "vitest"

vi.resetModules()
