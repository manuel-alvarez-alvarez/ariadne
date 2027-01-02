/**
 * The app's route table, and what the header calls each screen.
 *
 * Every route is here rather than one file per feature: there are eight of
 * them, half are a single line, and a `routes.tsx` that mounts one page said
 * less about the feature than the line it held.
 *
 * Tasks and sessions have no pages of their own — they open as side panels
 * driven by search params (see `paths.ts`) — so what is left of the old
 * `/goals`, `/goals/:goalId` and `/tasks/:taskId` links is a redirect onto the
 * board with the panel open.
 *
 * What the header calls each screen rides on the route's own `handle` — a
 * screen is named where it is mounted, and `AppShell` reads the deepest one
 * that declares a title.
 *
 * A hash router is used on purpose: in a packaged Tauri build the frontend is
 * served straight off the asset protocol with no history fallback, so a reload
 * on a deep link has to resolve client-side.
 */

import {
  createHashRouter,
  Navigate,
  type RouteObject,
  useParams,
  useSearchParams,
} from "react-router-dom"

import { AppShell, type PageHandle } from "@/components/app-shell"
import { AgentsPage } from "@/features/agents/agents-page"
import { AiGatewaysPage } from "@/features/ai-gateways/ai-gateways-page"
import { TasksPage } from "@/features/board/tasks-page"
import { ForgeIndex, ForgePage } from "@/features/forge/forge-page"
import { HostsPage } from "@/features/hosts/hosts-page"
import { IssuesPage } from "@/features/issues/issues-page"
import { PermissionsPage } from "@/features/permissions/permissions-page"
import { PullRequestsPage } from "@/features/pull-requests/pull-requests-page"
import { RepositoriesPage } from "@/features/repositories/repositories-page"
import { SessionsPage } from "@/features/sessions/sessions-page"
import { SkillsPage } from "@/features/skills/skills-page"
import { WorkflowsPage } from "@/features/workflows/workflows-page"
import { DashboardsPage } from "@/routes/dashboards"
import { RouteErrorPage } from "@/routes/error-page"
import { NotFoundPage } from "@/routes/not-found-page"
import { oldBoardLink, paths } from "@/routes/paths"
import { recordNavigation } from "@/telemetry/telemetry"

function OldBoardRedirect() {
  const [search] = useSearchParams()
  const { goalId } = useParams<{ goalId: string }>()
  return <Navigate to={oldBoardLink(search, goalId)} replace />
}

function TaskPanelRedirect() {
  const { taskId = "" } = useParams<{ taskId: string }>()
  return <Navigate to={paths.task(taskId)} replace />
}

const routes: RouteObject[] = [
  { index: true, element: <Navigate to={paths.tasks()} replace /> },
  { path: "tasks", element: <TasksPage />, handle: { title: "Tasks" } satisfies PageHandle },
  // Forge: what the forge integration (GitHub today) of an enabled
  // repository reads, one screen with a tab each. The screen's title is the
  // parent's.
  {
    path: "forge",
    element: <ForgePage />,
    handle: { title: "Forge" } satisfies PageHandle,
    children: [
      { index: true, element: <ForgeIndex /> },
      { path: "pull-requests", element: <PullRequestsPage /> },
      { path: "issues", element: <IssuesPage /> },
    ],
  },
  { path: "goals", element: <OldBoardRedirect /> },
  { path: "goals/:goalId", element: <OldBoardRedirect /> },
  { path: "tasks/:taskId", element: <TaskPanelRedirect /> },
  { path: "sessions", element: <SessionsPage />, handle: { title: "Sessions" } },
  { path: "skills", element: <SkillsPage />, handle: { title: "Skills" } },
  { path: "workflows", element: <WorkflowsPage />, handle: { title: "Workflows" } },
  { path: "agents", element: <AgentsPage />, handle: { title: "Agents" } },
  { path: "ai-gateways", element: <AiGatewaysPage />, handle: { title: "AI Gateways" } },
  // The models were folded into the agents screen; the address outlives it.
  { path: "models", element: <Navigate to={paths.agents()} replace /> },
  { path: "hosts", element: <HostsPage />, handle: { title: "Hosts" } },
  {
    path: "permissions",
    element: <PermissionsPage />,
    handle: { title: "Permissions" } satisfies PageHandle,
  },
  { path: "repositories", element: <RepositoriesPage />, handle: { title: "Repositories" } },
  {
    path: "dashboards",
    element: <DashboardsPage />,
    handle: { title: "Dashboards" } satisfies PageHandle,
  },
  { path: "*", element: <NotFoundPage /> },
]

export const router = createHashRouter([
  // A crash inside the shell is not a wrong address, and the two say different
  // things and offer different ways on: see `error-page.tsx`.
  { path: "/", element: <AppShell />, errorElement: <RouteErrorPage />, children: routes },
])

router.subscribe((state) => {
  const route = state.matches
    .map((match) => match.route.path)
    .filter((path): path is string => path !== undefined && path !== "*")
    .join("/")
  if (route) recordNavigation(`/${route.replace(/^\/+/, "")}`)
})
