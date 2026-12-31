/**
 * What the host hands this page on its own query string (desktop-app,
 * "Query parameters that the dashboard page reads").
 */
interface PageParams {
  daemonUrl: string
  /** The host the datasources query: a host name, or `all` for every host at once. */
  host: string
  dashboardName: string
  theme: "light" | "dark"
}

export function readPageParams(search: string): PageParams {
  const params = new URLSearchParams(search)
  return {
    daemonUrl: params.get("daemon") ?? "",
    host: params.get("host") || "local",
    dashboardName: params.get("dashboard") ?? "",
    theme: params.get("theme") === "dark" ? "dark" : "light",
  }
}
