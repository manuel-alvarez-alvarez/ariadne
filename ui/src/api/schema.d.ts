/**
 * Types generated from the ariadned OpenAPI document — DO NOT EDIT BY HAND.
 * Regenerate with `npm run gen:api` (see ui/README.md).
 */

export interface paths {
    "/v1/acp-agents": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Every installed and configured ACP agent with its last probe result,
         *     then every other agent of the index as `not_installed`.
         */
        get: operations["acp-agents_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/acp-agents/installed": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** How far this host is with the set of its source. */
        get: operations["acp-agents_set_status"];
        /**
         * Take the agents of a source, and install, upgrade and remove agents
         *     until this host has the same ones.
         * @description The answer comes when the set is saved. `GET` on the same path tells
         *     how far the work is.
         */
        put: operations["acp-agents_put_set"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/acp-agents/refresh": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Download the index, and probe every installed and configured agent
         *     again. It installs nothing: an agent with a newer version in the index
         *     gets an `upgrade_version`.
         * @description With a default decision model, `local` then starts to give each
         *     unranked model of its own and of its ready hosts a rank
         *     (models-effort-and-pins). The answer does not wait for it:
         *     `GET /v1/models/ranking` and the event `model_ranking_updated` say how
         *     far it is.
         */
        post: operations["acp-agents_refresh"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/acp-agents/{id}/icon": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Proxy one agent's configured or registry icon image.
         * @description The desktop webview's `img-src` allows no arbitrary external hosts so
         *     untrusted Markdown cannot load remote images. This route fetches only
         *     the URL recorded for a known agent in the registry, verifies that the
         *     upstream answers with an `image/*` content type within a size ceiling,
         *     and serves the bytes isolated with a sandbox CSP and `nosniff`.
         */
        get: operations["acp-agents_icon"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/acp-agents/{id}/install": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Install an agent of the index at the version of the index.
         * @description The answer comes when the install starts. `GET /v1/acp-agents` and the
         *     event `acp_agent_updated` carry its `operation` until it ends.
         */
        post: operations["acp-agents_install"];
        /**
         * Remove an installed agent and its files. Its flags, pins and model
         *     settings stay.
         */
        delete: operations["acp-agents_uninstall"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/acp-agents/{id}/upgrade": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Upgrade an installed agent to the version of the index. The old
         *     version stays until the new one passes its probe.
         */
        post: operations["acp-agents_upgrade"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/agents": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Every registry agent's flags, in registry order. An agent nobody set
         *     flags for is listed with none.
         */
        get: operations["agents_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/agents/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Replace a registry agent's flags.
         * @description The agent may be one only a `ready` host's `GET /v1/acp-agents`
         *     lists: the flags are stored here and pushed to the hosts (hosts).
         *
         *     The list is replaced whole, and an empty one is a legitimate answer.
         *     Restoring the defaults is this same call with the `default_flags` the
         *     GET hands out — nothing else to learn, and nothing that can drift from
         *     them.
         */
        put: operations["agents_update"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/ai-gateways": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["ai-gateways_list"];
        put?: never;
        post: operations["ai-gateways_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/ai-gateways/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["ai-gateways_get"];
        /**
         * Write the address and the key of a gateway, and add it where no gateway has
         *     the name. An absent `api_key` keeps the stored key, and an empty one clears
         *     it. The coding models stay.
         */
        put: operations["ai-gateways_update"];
        post?: never;
        delete: operations["ai-gateways_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/ai-gateways/{name}/coding-models": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Replace the coding models of a gateway: the models that a coding agent can
         *     run on. The gateway must list each model that is new to the list as a chat
         *     model. A list that takes models away reads no gateway.
         */
        put: operations["ai-gateways_set_coding_models"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/ai-gateways/{name}/models": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The models the gateway lists now, read from the gateway itself. */
        get: operations["ai-gateways_models"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/attention": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Every item a human has something to do about right now: read off every
         *     registered producer (`crate::attention`), not inferred here from a task
         *     or a session's bare status.
         */
        get: operations["attention_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/attention/{id}/dismiss": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["attention_dismiss"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/config/sync": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["hosts_status"];
        put: operations["hosts_apply"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/dashboards": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["dashboards_list"];
        put?: never;
        post: operations["dashboards_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/dashboards/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["dashboards_get"];
        put: operations["dashboards_update"];
        post?: never;
        delete: operations["dashboards_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/dashboards/{name}/reset": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["dashboards_reset"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/decision-model": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["ai-gateways_default_model"];
        put: operations["ai-gateways_set_default_model"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/doctor": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * What the daemon sees: its PATH, the binaries on it, and the state of the
         *     directories it works in.
         */
        get: operations["system_report"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/events": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List agent events (poll with `after` for tailing, or read the newest with
         *     `order=desc` and walk back with `before`).
         */
        get: operations["events_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/events/stream": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Subscribe to the live domain-event stream.
         * @description Every state change in the daemon — from HTTP calls, from the scheduler and
         *     from agent activity alike — is published here. Each message carries a fresh
         *     ULID `id`, the event kind as its `event` name, and the full updated DTO as
         *     `data`, so clients patch their state without refetching.
         *
         *     Not every event is a database write. `task_branch_updated` is published by
         *     the daemon's watch on each live task's branch ref, so a commit an agent
         *     makes in its worktree — which changes nothing in the store — still says
         *     that the task's diff (`GET /v1/tasks/{id}/diff`) is no longer the one you
         *     hold. It carries the branch and the full sha of its new head.
         *
         *     There is **no replay or backfill**: the `id` is informational and
         *     `Last-Event-ID` is ignored. On (re)connect, refetch the REST state you care
         *     about and then follow the stream.
         *
         *     Besides the domain events there is a `heartbeat` event (a `HeartbeatDto`:
         *     the daemon's `version` and its `started_at`), sent as the connection opens
         *     and every 15 s an idle connection goes without one. It is a named event
         *     rather than the SSE comment other streams keep alive with, because a
         *     browser's `EventSource` never surfaces a comment: a client watches it to
         *     tell a live daemon from a dead one, and a changed `started_at` to tell a
         *     restarted daemon from the one it was talking to.
         *
         *     A source daemon names itself with `source`, its persistent daemon ID.
         *     Its stream then also carries `source_post` frames (`SourcePostDto`): the
         *     posts of worker agents to the orchestrator of that source
         *     (posts-to-a-session). A post goes on the newest open stream of the source
         *     alone, at once, and no stream gets it again.
         *
         *     A source daemon that sends `link=v1` opens a link stream (daemon-link). It
         *     carries only the task, branch and session frames of the source's tasks,
         *     `host_updated` and `host_deleted` of `local`, and the posts. Each such
         *     frame has its ring position as `id`. With `after`, a position of the
         *     current ring, the stream sends each later frame again. A `link` frame
         *     (`LinkDto`) then says whether it did, and an idle stream sends a
         *     `heartbeat` with its `cursor` at each host check.
         *
         *     A client that falls too far behind loses events. It is never left silently
         *     stale: the daemon sends a final `resync` event (`{"missed": n}`) and closes
         *     the connection, so an `EventSource` reconnects and takes the refetch path
         *     above.
         */
        get: operations["events_stream"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/explanations/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Submit the walkthrough, once, from the explanation's own session. The
         *     session ends after the turn.
         */
        put: operations["explanations_submit"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/fleet": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The fleet state of each source daemon that pushed one, sorted by its
         *     daemon ID, with the time at which this host received it.
         */
        get: operations["fleet_get"];
        /**
         * Keep the fleet state of a source daemon where its revision is higher than
         *     the one kept. A lower or equal revision changes nothing and answers the
         *     state kept. A request with a session header is refused: no agent writes a
         *     fleet state.
         */
        put: operations["hosts_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/forge/detect": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Detect the forge a checkout's remote is on, the same way registration
         *     does. Null for a checkout with no usable forge remote.
         */
        post: operations["repositories_detect"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/forge/tunnel": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The tunnel switch, the tunnel state and the bound listener address. */
        get: operations["repositories_get_tunnel"];
        /**
         * Turn the tunnel on or off. Off closes it, and every integration fetches on
         *     its timer; the hooks stay registered.
         */
        put: operations["repositories_set_tunnel"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List goals. */
        get: operations["goals_list"];
        put?: never;
        /**
         * Make the linked goal of a far task, for the daemon that sends the task
         *     (hosts). No other goal can be created: each piece of work is a task.
         */
        post: operations["goals_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{goal_id}/tasks": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Create a task in a goal that left planning (orchestrator via MCP, or the
         *     user). The tasks of a goal in planning come from its plan document.
         */
        post: operations["goals_tasks_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Inspect a goal. */
        get: operations["goals_get"];
        put?: never;
        post?: never;
        /** Delete a finished goal and everything under it. */
        delete: operations["goals_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{id}/cancel": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Cancel a goal. */
        post: operations["goals_cancel"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{id}/complete": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Complete the goal: it moves active -> completed and every session of it
         *     is torn down.
         * @description The orchestrator's call, because it is the only agent that knows whether
         *     the plan did what the goal asked for — the daemon can see that every task
         *     ended, and not whether the goal is met. The user's too: it is their goal,
         *     and a goal whose orchestrator will not start is otherwise one nothing can
         *     close.
         *
         *     What the daemon checks is the part it can see. A goal with a task still
         *     going is not one anybody may declare finished, however sure they are.
         */
        post: operations["goals_complete"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{id}/plan": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Read the plan document of a goal: its last revision, or the one the query
         *     names.
         */
        get: operations["goals_plan_get"];
        /**
         * Save the next revision of the plan document of a goal in planning, with
         *     the problems its check finds. A text that has problems is saved too.
         */
        put: operations["goals_save"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{id}/plan/approve": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Approve the last revision of the plan document of a goal in planning. The
         *     daemon creates every task of the document, or none, and the goal becomes
         *     active. The call is the user's alone.
         */
        post: operations["goals_approve"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{id}/plan/review": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Send the last revision of a goal's plan document back to its live
         *     orchestrator for review (plan-documents). The call is the user's alone.
         * @description The daemon hands the orchestrator the last revision and its difference from
         *     the orchestrator's own last revision. While the review turn runs, the user
         *     cannot save or approve; the state ends when the turn ends, fails, or the
         *     session stops.
         */
        post: operations["goals_review"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/goals/{id}/title": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Set a provisional goal's title as its own orchestrator. */
        put: operations["goals_set_title"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/health": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Daemon liveness probe. */
        get: operations["system_health"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/host-setups": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["hosts_list_setups"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["hosts_get"];
        put?: never;
        post: operations["hosts_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/-/healthy": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /-/healthy on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: never;
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/api/v1/label/{name}/values": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /api/v1/label/{name}/values on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    "match[]"?: string;
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                    name: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/api/v1/labels": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /api/v1/labels on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    "match[]"?: string;
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        /**
         * POST /api/v1/labels on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        post: {
            parameters: {
                query?: {
                    "match[]"?: string;
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/api/v1/metadata": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /api/v1/metadata on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    metric?: string;
                    limit?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/api/v1/parse_query": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /api/v1/parse_query on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    query?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        /**
         * POST /api/v1/parse_query on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        post: {
            parameters: {
                query?: {
                    query?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/api/v1/query": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /api/v1/query on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    query?: string;
                    time?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        /**
         * POST /api/v1/query on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        post: {
            parameters: {
                query?: {
                    query?: string;
                    time?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/api/v1/query_range": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /api/v1/query_range on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    query?: string;
                    start?: string;
                    end?: string;
                    step?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        /**
         * POST /api/v1/query_range on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        post: {
            parameters: {
                query?: {
                    query?: string;
                    start?: string;
                    end?: string;
                    step?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/api/v1/series": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /api/v1/series on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    "match[]"?: string;
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        /**
         * POST /api/v1/series on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        post: {
            parameters: {
                query?: {
                    "match[]"?: string;
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/loki/api/v1/index/stats": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /loki/api/v1/index/stats on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: never;
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/loki/api/v1/index/volume": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /loki/api/v1/index/volume on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: never;
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/loki/api/v1/label/{name}/values": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /loki/api/v1/label/{name}/values on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                    name: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/loki/api/v1/labels": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /loki/api/v1/labels on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/loki/api/v1/query": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /loki/api/v1/query on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    query?: string;
                    time?: string;
                    limit?: string;
                    direction?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/loki/api/v1/query_range": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /loki/api/v1/query_range on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    query?: string;
                    start?: string;
                    end?: string;
                    limit?: string;
                    direction?: string;
                    step?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/loki/api/v1/series": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * GET /loki/api/v1/series on one host or on all
         * @description `{host}` is a host name, `local` or `all`. With `all` the answers of the ready hosts are merged, each series, stream and label set gets a `host` label, and failed hosts are listed in `warnings`.
         */
        get: {
            parameters: {
                query?: {
                    "match[]"?: string;
                    start?: string;
                    end?: string;
                };
                header?: never;
                path: {
                    host: string;
                };
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description The host's answer, or the merged answers of every host */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description Unknown host */
                404: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
                /** @description The host is not ready */
                503: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content?: never;
                };
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{host}/models": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The model catalog of one host: this daemon's own for `local`, the far
         *     daemon's `GET /v1/models` for a `ready` host.
         */
        get: operations["hosts_models"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        delete: operations["hosts_delete"];
        options?: never;
        head?: never;
        patch: operations["hosts_patch"];
        trace?: never;
    };
    "/v1/hosts/{name}/reconnect": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Make one configured host reconnect at once, and answer the host once it
         *     has acted on it.
         */
        post: operations["hosts_reconnect"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/setup": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["hosts_setup_status"];
        put?: never;
        post: operations["hosts_setup"];
        /** Delete the saved record of a setup that stopped. The worker keeps its files. */
        delete: operations["hosts_discard_setup"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/setup/inspect": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["hosts_inspect_setup"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/setup/resume": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["hosts_resume_setup"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/setup/review": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["hosts_review_setup"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/setup/steps/{step}/skip": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Skip one failed step of a stopped setup or update, so that it goes on past it. */
        post: operations["hosts_skip_setup_step"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/sync": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Start the push of everything to one `ready` host now, and reset the wait
         *     of its retries. Answers the host once the push has started.
         */
        post: operations["hosts_sync"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/update": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["hosts_update_status"];
        put?: never;
        post: operations["hosts_update"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/hosts/{name}/version": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Resolve a named host on this daemon, where its SSH forward is reachable. */
        get: operations["hosts_version"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/logs": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Recent daemon log lines, read off the telemetry store, oldest first. */
        get: operations["logs_snapshot"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/logs/stream": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Follow the daemon log.
         * @description The stream opens with a `snapshot` event carrying the current tail of
         *     the telemetry store (a `LogSnapshotResponse`, what `GET /v1/logs` would
         *     have returned), then sends a `delta` event per new line (a
         *     `LogLineDto`), fed by the telemetry log exporter as it writes. Payloads
         *     are compact JSON, so log content cannot break SSE framing. There is no
         *     replay on reconnect: every connection starts over from a fresh snapshot,
         *     which is also the resync path for a follower that fell behind and was
         *     dropped.
         */
        get: operations["logs_stream"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/maintenance": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["hosts_maintenance_status"];
        put?: never;
        post: operations["hosts_maintenance"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/models": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Everything an agent can be pinned to, `<agent>:<model>` apiece: the
         *     models discovery found each registry agent offering, grouped by agent.
         *     No bare-agent entry: a model is required wherever an agent is pinned,
         *     so there is nothing an agent on its own could be staffed as.
         * @description Each entry carries the efforts it can be run at, as the agent offered
         *     them, and which of them it runs by default. Every entry says whether
         *     an agent can be staffed on it. A model the user turned off stays in
         *     the list, off: a catalog that hid it would leave nothing to turn back
         *     on, and nothing to say why a pin naming it is refused.
         */
        get: operations["models_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/models/batch": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Update the rank and enabled flag of several models together.
         * @description The ids need not be in this daemon's catalog: a model only a remote
         *     host discovered is stored all the same, as the sync push does. The
         *     batch lands whole or not at all, and it cannot leave a non-empty local
         *     catalog with nothing enabled. The answer lists each requested model as
         *     stored, in request order.
         */
        put: operations["models_batch"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/models/enabled": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Turn one entry of the catalog on or off.
         * @description The catalog is discovery, so this writes only the exception:
         *     an id that neither this daemon's catalog nor a `ready` host's carries
         *     is a 404, and the last entry left
         *     on cannot be turned off — a plan needs something to be staffed on, and
         *     a daemon that can staff nothing is not a state to leave a user in.
         */
        put: operations["models_set_enabled"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/models/rank": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Set or clear a catalog entry's rank without changing its enabled flag. */
        put: operations["models_set_rank"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/models/ranking": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * How far the ranking that a refresh started is, or how the last one
         *     ended (models-effort-and-pins). A daemon start begins with no ranking.
         */
        get: operations["models_ranking"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/models/sync": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Store the ranks and disabled flags another daemon pushes (hosts).
         * @description An id that no catalog entry carries is stored all the same: the
         *     catalog lists only what discovery found, so the entry has no effect
         *     until the model appears, and the list stays as it was. The last model
         *     of the catalog left on still cannot be turned off.
         */
        put: operations["models_sync"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/permissions/ai": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The AI permission settings, and whether the gateway lists the model now. */
        get: operations["permissions_get"];
        /**
         * Change the AI permission settings. An absent field stays as it was, and a
         *     `null` gateway or model is cleared.
         * @description `enabled: true` is refused, and writes nothing, unless the gateway lists
         *     the model as a decision model now.
         */
        put: operations["permissions_update"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/permissions/ai/test": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Score one request with the AI permission model without selecting an option
         *     or changing any permission state.
         */
        post: operations["permissions_test"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/permissions/learned": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["permissions_list_learned"];
        put?: never;
        /**
         * Write one learned row whole: what another daemon pushes when it syncs
         *     this one (hosts). A row with the same repository, tool name, level and key
         *     keeps its id and `created_at`.
         */
        post: operations["permissions_record_learned"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/permissions/learned/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["permissions_get_learned"];
        /** Widen or narrow a learned row: the only write a person makes on one. */
        put: operations["permissions_update_learned"];
        post?: never;
        delete: operations["permissions_delete_learned"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/prices": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The price of each model, in USD for each million tokens. */
        get: operations["models_price_table"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The open requests of the enabled repositories, answered from the last
         *     fetch of each (pull-requests): every one, or with `role` and `requested` the
         *     user's own or the ones that ask for their review, each with what Ariadne
         *     keeps of it where it works on it. A repository with no fetch yet answers
         *     none of its requests. With `task`, the request a task opened, which its
         *     author keeps (workflows). `q` narrows every held request before the list is
         *     cut into pages of [`PULL_REQUEST_PAGE_SIZE`], the most recently updated
         *     first; `cursor` names the page after the one that sent it.
         */
        get: operations["pull-requests_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/refresh": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["pull-requests_refresh"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * A request Ariadne works on, as the last fetch found it, or read off the
         *     forge now where nothing has read it yet (pull-requests).
         */
        get: operations["pull-requests_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/comments": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The comments of a request Ariadne works on, read off the forge now, with
         *     the marks beside them; with `unanswered_only`, the threads that wait on
         *     the integration login.
         */
        get: operations["pull-requests_comments"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/comments/{comment_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** One comment of a request Ariadne works on, read off the forge now. */
        get: operations["pull-requests_comment"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/comments/{comment_id}/escalate": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Escalate the thread of one comment to a human (pull-requests): the keeping
         *     agent and the reviewer disagree, and a person settles it on the forge. The
         *     request's keeping agent escalates any comment: the current column agent of
         *     the task that opened it (`Seat::Agent`), or the keeper of a request kept by
         *     hand (`Seat::Keeper`, babysitting-a-request-by-hand). Its review session
         *     (`Seat::Reviewer`, reviewing-a-request) escalates only a comment the review
         *     posted alone: a `from_review` comment of the integration login. The daemon
         *     marks the comment and raises a `pull_request` attention item for its thread
         *     (needs-attention), the same whichever seat escalated. It calls no forge and
         *     posts nothing: the comment is looked up in the last read alone.
         */
        post: operations["pull-requests_escalate"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/comments/{comment_id}/reply": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Reply to one comment. The daemon posts the reply through the forge CLI,
         *     marks it the review's where a review session posts it (reviewing-a-request),
         *     and reads the request again.
         */
        post: operations["pull-requests_reply"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/comments/{comment_id}/resolve": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Resolve the thread of one comment, once a push fixed what it found
         *     (reviewing-a-request). Only a review session resolves, and only a thread it
         *     opened under the integration login: the threads of anyone else stay open for
         *     the person who wrote them.
         */
        post: operations["pull-requests_resolve"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/diff": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The change of the request (reviewing-a-request): `git diff <base>...<head>`,
         *     or `git diff <since>..<head>` where `since` is given, read where
         *     [`read_change`] finds it. The base is the remote's copy of the base branch
         *     where the checkout holds one, else the local branch. The request's explainer
         *     reads the whole change as its explanation started on it (explanations).
         */
        get: operations["pull-requests_diff"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/explanation": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The explanation of the request's change that the user asked for last. */
        get: operations["explanations_of_pull_request"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/explanations": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Start an explanation of the request's change: a fresh explainer session
         *     in the worktree of its reviewer, or of the task that opened it, or in one
         *     cut at the head of the request, on the model of the body. A kept
         *     explanation of the same change, model and effort is answered instead, with
         *     no session.
         */
        post: operations["explanations_start_of_pull_request"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/files": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** One file at the head of a request's change. */
        get: operations["pull-requests_pull_request_file"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/reviews": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Post one round of a review of a request, in the user's name
         *     (reviewing-a-request): only its new findings, as one review of inline
         *     comments, each led by its priority. There is no summary of any kind. A round
         *     with an empty body and no finding is quiet: it records the reviewed revision
         *     and posts nothing. `request_changes` stands on a P0 or P1 finding, new or
         *     still open. Any other event is refused, an approval above all: the user
         *     gives every approval. What it posted is marked as the review's.
         */
        post: operations["pull-requests_submit_review"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/pull-requests/{id}/tree": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The files at the head of a request's change, and the ones it deleted. */
        get: operations["pull-requests_pull_request_tree"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/protocol": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tasks_protocol"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/read": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Read many tasks in one request: what a source reads again after a link
         *     stream that did not resume (daemon-link, "Batched read when not resumed").
         *     The answer keeps the order of `ids`. An id that names no task is in
         *     `missing`. A request takes 500 ids at most.
         */
        post: operations["tasks_read"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put: operations["remote-tasks_put"];
        post?: never;
        /**
         * Delete the copy of a task that its source deletes (hosts, "Deletion of a
         *     far task").
         */
        delete: operations["remote-tasks_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/{id}/authorize": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_authorize"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/{id}/dependency-failure": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_dependency_failure"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/{id}/posts": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Put a post of the source orchestrator into the live session of the agent
         *     of one column of a worker-protocol task on this worker. The worker applies
         *     the rules of a local post.
         */
        post: operations["tasks_post_from_source"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/{id}/retry-dependency": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_retry_dependency"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/remote-tasks/{id}/revoke": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Revoke the copy of a task that a move made (hosts): the source moved the
         *     task to another host. A copy that has not started is cancelled in one
         *     write, so it never starts. A later copy is left as it is, and so,
         *     without `force`, is a copy that started or has a running agent.
         */
        post: operations["tasks_revoke"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List repositories. */
        get: operations["repositories_list"];
        put?: never;
        /** Create a repository. */
        post: operations["repositories_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/clone": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Clone a forge repository into `~/workspace/<name>` and register it.
         * @description A checkout of the same forge repository that is already at the
         *     destination is registered, and nothing is cloned. Any other content there
         *     refuses the request and stays as it is (hosts, "Other content at the
         *     destination").
         */
        post: operations["repositories_clone"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get a repository. */
        get: operations["repositories_get"];
        /** Update a repository. */
        put: operations["repositories_update"];
        post?: never;
        /** Delete a repository. */
        delete: operations["repositories_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/issues": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["issues_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/issues/{number}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["issues_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/pull-requests/search": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["pull-requests_search"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/pull-requests/{number}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * One open request of a repository (pull-requests): its own read, its checks
         *     and its comments, with what Ariadne keeps of it where it works on it. What
         *     the desktop's panel shows. Where the daemon holds a read of the request, the
         *     route answers it at once and reads the forge behind the answer, and
         *     `pull_requests_changed` says that the read found a change. With no held
         *     read, and for a session, the route reads the forge before it answers.
         */
        get: operations["pull-requests_get_by_number"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/pull-requests/{number}/ariadne-babysit": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Ask Ariadne to keep any open request by hand on the model the user
         *     picks, or stop asking (babysitting-a-request-by-hand), regardless of its
         *     author. Asking starts one staffed task for the babysit, with no goal and no
         *     orchestrator, in one `babysit` column that Ariadne fixes: the model must be
         *     ranked inside that column's band, else 400. Asking again keeps the open task
         *     and moves its pin and skills. A request a task already keeps is refused to
         *     avoid competing keepers. The task finishes when the request merges and fails
         *     on close. Stopping cancels the task and ends only the keeper session,
         *     preserving an asked review. Pushes use the head repository and remain
         *     subject to its permissions.
         */
        put: operations["pull-requests_ask_babysit"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/pull-requests/{number}/ariadne-review": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Ask Ariadne to review any open request on the model the user picks,
         *     or stop asking (reviewing-a-request). Authorship and GitHub review
         *     assignments do not restrict the ask. Asking starts one staffed task for the
         *     review, with no goal and no orchestrator, in one `review` column that
         *     Ariadne fixes: the model must be ranked inside that column's band, else 400.
         *     Asking again keeps the open task and moves its pin and skills. The session
         *     waits while the request is a draft. A review of the user's own request posts
         *     as a comment; other reviews may request changes. The task finishes when the
         *     request merges, and fails if the request closes. Stopping cancels the task
         *     and ends only the reviewer session, keeping any task or keeper that also
         *     works on the request.
         */
        put: operations["pull-requests_ask_review"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/pull-requests/{number}/keeper-turn": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Ask the current keeper to read the request again now. */
        post: operations["pull-requests_keeper_turn"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/repositories/{id}/pull-requests/{number}/review-round": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["pull-requests_review_round"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List Ariadne sessions, newest activity first. A goal or task filter
         *     adds the worker sessions of its far tasks, under their `far~` ids (hosts).
         */
        get: operations["sessions_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Inspect a session. */
        get: operations["sessions_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/config": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Change the mode or one config option of a live session.
         * @description The choice is pending in the session's trajectory until the agent confirms
         *     it, or refused there with the reason. A choice made during a turn goes to
         *     the agent once the turn ends. Only the user may choose: a mode decides
         *     which calls an agent approves by itself.
         */
        post: operations["sessions_set_session_config"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/cancel": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Cancel the turn a session is running, or one subagent of it.
         * @description With no body, or a body naming no `subagent_id`, sends ACP
         *     `session/cancel` for the session's own turn while its `session/prompt` is
         *     still in flight. The turn then ends as any other does — the text so far
         *     stored, then a `stop` whose `stop_reason` is `cancelled`. A session that
         *     is not live, one whose agent process is gone, and one between turns all
         *     have nothing to cancel, and say so with `409`.
         *
         *     Naming a `subagent_id` (acp-runtime) sends `session/cancel` with that
         *     child's own session id instead, and leaves the session's own turn as it is.
         *     It is refused with `409` where the child is unknown, has already ended, or
         *     never advertised the capability in its announcement.
         */
        post: operations["sessions_console_cancel"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/files": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The paths in the working directory of a session that match a query, for
         *     `@` completion: the files that Git does not ignore, and their
         *     directories.
         */
        get: operations["sessions_console_files"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/input": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Type into a session.
         * @description While a permission request is pending, the text selects that request's
         *     option; otherwise it becomes a fresh `session/prompt` — sent at once if
         *     the agent is between turns, or queued, in order, behind whichever one is
         *     running and sent the moment it ends. With `delivery: "now"`, a turn that
         *     runs takes the text at once where the agent steers; elsewhere the turn is
         *     cancelled and the text goes out before each queued prompt (acp-runtime,
         *     "Agent without steering").
         *
         *     `attachments` go with the text, wherever it goes (acp-runtime, "Attachments
         *     of console input"). A pending permission request takes none, so it refuses
         *     the input.
         *
         *     Both halves of "live" matter: the row's status, because a finished
         *     session takes no more input, and the runtime itself, which has no agent to
         *     hand a prompt to for a session whose process is gone.
         *
         *     And it is the user acting on the session, so whatever it was flagged for
         *     comes down with the input: a permission answered, a question typed back,
         *     a message read. An agent still blocked raises its own again with its next
         *     event. The scheduler hears about it as it does about an ingested event, so
         *     the quiet clock and the stream follow.
         */
        post: operations["sessions_console_input"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/login": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Start an agent login or retry the action blocked on login. */
        post: operations["sessions_console_login"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/queue/{message_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /**
         * Take a queued console message back: the agent never gets it (acp-runtime,
         *     "Removal of a queued message"). The answer holds its text, for a client that
         *     edits it.
         */
        delete: operations["sessions_console_queue_remove"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/queue/{message_id}/move": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Move a queued console message among the queued ones (acp-runtime, "Move of a
         *     queued message").
         */
        post: operations["sessions_console_queue_move"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/queue/{message_id}/send": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Send one queued console message now (acp-runtime, "Send of a queued
         *     message", "Input sent now during a turn").
         */
        post: operations["sessions_console_queue_send"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/console/terminal": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * A session's full-screen console as a terminal.
         * @description Upgrades to a WebSocket. The client sends JSON text frames — a `resize`
         *     with the terminal's columns and rows first and on every change, a `key`
         *     per key press, a `paste` per pasted text and a `mouse` per wheel step or
         *     click (`TerminalClientMessage`) — and reads binary frames of terminal
         *     bytes that draw the console, plus a text frame carrying the session's
         *     status as the socket opens and as it ends (`TerminalServerMessage`).
         *     Closing the socket ends the console and leaves the session running; the
         *     session ending, Ctrl-C twice or Ctrl-D close the socket. Only the user may
         *     change the mode or a config option here: the console refuses an agent's
         *     choice.
         */
        get: operations["sessions_console_terminal"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/kill": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Kill a session's agent process. */
        post: operations["sessions_kill"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/questions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The questions the session's agent waits on, oldest first, each with the
         *     form the agent sent, unchanged.
         */
        get: operations["sessions_list_questions"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/questions/{question_id}/answer": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Answer one question: `accept` with the form content, `decline` or
         *     `cancel`. The agent reads it as the result of its request. One answer
         *     closes the question, and a second is refused.
         */
        post: operations["sessions_answer_question"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/resume": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Revive an ended session: a new agent process, same agent conversation
         *     (resumed via the stored internal session id). Returns the session to
         *     attach to, which is this one either way — relaunched under its own id, or
         *     untouched when its agent turned out to be alive already.
         * @description A missing worktree falls back to the repository checkout. A completed
         *     goal stays completed while its session runs again.
         */
        post: operations["sessions_resume"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/switch": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Switch a session to another model or agent. A same-agent switch keeps the
         *     session and conversation; another agent starts a new session on the seat.
         * @description A user may switch manually to a disabled manual-only model. An agent
         *     session must switch only to a model automatic staffing can use. A session
         *     of a cancelled goal is refused.
         */
        post: operations["sessions_switch_session"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/trajectory": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The session's trajectory: the newest turns, oldest first, the running
         *     one with its last steps. With `before`, a page of the whole turns older
         *     than that turn, at `rev` 0: a page is read from the store and is no
         *     revision of the stream. With `subagent`, each turn carries that
         *     subagent's steps.
         */
        get: operations["sessions_trajectory_snapshot"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/trajectory/blobs/{event_id}/{index}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The bytes of one image, audio or resource block, with its MIME type: the
         *     `blob` URL of a content block names it by its stored event and its place.
         */
        get: operations["sessions_trajectory_blob"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/trajectory/items/{item_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The full detail of one `tool_call` step, by its kind: the command and
         *     its output, the change of each file, the text read, a search's or a
         *     fetch's result, or the content blocks of any other call. A running call
         *     shows its latest stored progress. With `raw=true`, the raw input and
         *     output as well.
         */
        get: operations["sessions_trajectory_item"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/trajectory/stream": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Follow a session's trajectory.
         * @description Opens with a `snapshot` (`TrajectorySnapshotDto`), then an `update` per
         *     revision (`TrajectoryUpdateDto`), each `rev` one more than the one
         *     before. Streamed text arrives as `text_append` ops. A client that falls
         *     behind gets a `resync` (`ResyncDto`) and the connection closes; a
         *     reconnect opens on a new snapshot.
         */
        get: operations["sessions_trajectory_stream"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sessions/{id}/trajectory/turns/{turn_id}/steps": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * One page of the steps of a turn, oldest first: the `limit` steps before
         *     the step `before`, or the turn's last ones, and how many come before
         *     them. With `subagent`, that subagent's steps in the turn.
         */
        get: operations["sessions_trajectory_steps"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/skills": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List every skill, shipped and written, by name. */
        get: operations["skills_list"];
        put?: never;
        /**
         * Create a skill of the user's own.
         * @description It carries its own document: nothing Ariadne ships answers to its name, so
         *     there is nothing behind it to fall back to.
         */
        post: operations["skills_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/skills/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get one skill by name. */
        get: operations["skills_get"];
        /** Write a new document over a skill's. */
        put: operations["skills_update"];
        post?: never;
        /** Delete a skill of the user's own (409 for a built-in, or while loaded). */
        delete: operations["skills_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/skills/{name}/document/reset": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Put a built-in skill back on the document Ariadne ships. */
        post: operations["skills_reset_document"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/sync/digest": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * What this daemon holds of each setting a source syncs to it (daemon-link,
         *     "Digest route"). The `ETag` is the digest of the whole, and an equal
         *     `If-None-Match` gets `304`.
         */
        get: operations["hosts_digest"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List tasks as short rows, one page at a time, newest first. */
        get: operations["tasks_list"];
        put?: never;
        /**
         * Create a task. The user creates one with no parent, which runs the
         *     workflow that the request names, else the default of its repository. The
         *     agent of a fan-out step creates a subtask.
         */
        post: operations["tasks_create_standalone"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Inspect a task. */
        get: operations["tasks_get"];
        put?: never;
        post?: never;
        /**
         * Delete a task that ended, with its sessions, events and usage. Only the
         *     user deletes one. The branch and the worktree stay on disk
         *     (goal-and-task-lifecycle, "Branch and worktree of a deleted task").
         */
        delete: operations["tasks_delete"];
        options?: never;
        head?: never;
        /**
         * Edit a task that is not running (orchestrator or user): pending, ready,
         *     or failed and waiting for a retry.
         */
        patch: operations["tasks_update"];
        trace?: never;
    };
    "/v1/tasks/{id}/approve": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * The user approves the step that the task waits on. Its second gate is
         *     checked again first, and a refusal leaves the task waiting.
         */
        post: operations["tasks_approve_step"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/cancel": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Cancel a task: the user's, or the orchestrator's, which holds the plan
         *     the task belongs to.
         * @description Who called it is read from the session header rather than assumed, so the
         *     transition log says which of the two it was — and so the state machine
         *     refuses a column's agent reaching for it.
         */
        post: operations["tasks_cancel"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/diff": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Diff of the task branch against its base (`git diff base...branch`), or,
         *     once the task is merged, the diff its merge commit brought into the base.
         *     A task that reviews or babysits a pull request answers the request's diff.
         *     The task's explainer reads the change as its explanation started on it.
         */
        get: operations["tasks_diff"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/explanation": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The explanation of the task's change that the user asked for last. */
        get: operations["explanations_of_task"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/explanations": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Start an explanation of the task's change: a fresh explainer session in
         *     the task's worktree, or in one cut at the head of the change, on the model
         *     of the body. A kept explanation of the same change, model and effort is
         *     answered instead, with no session.
         */
        post: operations["explanations_start_of_task"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/files": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** One file at the head of the task's change. */
        get: operations["tasks_file"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/move": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Move a task that has no running agent to another host. */
        post: operations["tasks_move_task"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/posts": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Put the body into the live session of the orchestrator or of the agent
         *     of one column, on one task of this host or a worker-protocol task on
         *     another.
         * @description Each refusal is a bad request with the sentence the caller reads.
         */
        post: operations["tasks_post_to_session"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/pull-request": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Open the pull request a task lands by, through the repository's own
         *     forge CLI, and answer its URL.
         * @description The daemon runs the forge call, never the agent: `gh` only ever runs
         *     here, with the authentication the user already set up for it
         *     ([`crate::forge`]). The current column's agent supplies only what the
         *     daemon cannot read off the task or the repository — the title and the
         *     body — and gets the URL back to show the user.
         *
         *     One request per task: a task that already has a `pr_url` answers it again
         *     and opens nothing, so a retried call never opens a second request.
         */
        post: operations["tasks_open_pull_request"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/retry": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Retry a failed task: failed -> ready, which starts it on its first column
         *     again. The user's call, and the orchestrator's — the daemon wakes it when
         *     a task fails, and retrying is one of the three answers it has. A task
         *     with a column nobody staffs is refused by that column's name.
         */
        post: operations["tasks_retry"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/send-back": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * The user sends back the step that the task waits on, with a note for the
         *     agent that gets the work.
         */
        post: operations["tasks_send_step_back"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/step/complete": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_complete"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/step/fail": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_fail"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/title": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Set a provisional standalone task's title as its own agent. */
        put: operations["tasks_set_title"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/transitions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Transition audit log of a task. */
        get: operations["tasks_list_transitions"];
        put?: never;
        /** Request a status transition. The actor is derived from the call context. */
        post: operations["tasks_transition"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/tasks/{id}/tree": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** The files at the head of the task's change, and the ones it deleted. */
        get: operations["tasks_tree"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/version": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Daemon name and version. */
        get: operations["system_version"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/workflows": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List every workflow, shipped and written, by name. */
        get: operations["workflows_list"];
        put?: never;
        /**
         * Create a workflow of the user's own. It carries its own document: nothing
         *     Ariadne ships answers to its name, so there is nothing behind it to fall
         *     back to.
         */
        post: operations["workflows_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/workflows/parse": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Parse a document without saving it anywhere: the picker a workflow editor
         *     checks a draft against before it writes one.
         */
        post: operations["workflows_parse"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/workflows/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get one workflow by name. */
        get: operations["workflows_get"];
        /** Write a new document over a workflow's. */
        put: operations["workflows_update"];
        post?: never;
        /** Delete a workflow of the user's own (409 for a built-in). */
        delete: operations["workflows_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/workflows/{name}/reset": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Put a built-in workflow back on the document Ariadne ships. */
        post: operations["workflows_reset"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /** @description One ACP agent known to the daemon and its latest discovery result. */
        AcpAgentDto: {
            capabilities: components["schemas"]["AcpCapabilitiesDto"];
            /**
             * @description Program followed by its arguments. Empty for an agent that is not
             *     installed.
             */
            command: string[];
            /** @description One flag for every optional capability that is absent. */
            degraded: components["schemas"]["AcpDegradation"][];
            /** @description The description of the index entry, or null. */
            description?: string | null;
            /**
             * @description The URL of the agent's icon: set on the `[[acp_agents]]` config entry,
             *     else taken from the ACP registry index for its id, or null where
             *     neither names one.
             */
            icon?: string | null;
            /** @description Stable id used as the model-id prefix. */
            id: string;
            /** @description The version of the index, or null. */
            index_version?: string | null;
            install?: components["schemas"]["AgentInstallDto"] | null;
            kind?: components["schemas"]["AgentInstallKind"] | null;
            /** @description The name of the index entry, else the id. */
            name?: string;
            operation?: components["schemas"]["AgentOperationDto"] | null;
            /** @description True when an unfinished goal or task pins a model of the agent. */
            pinned?: boolean;
            /** @description Why discovery rejected this agent. */
            rejection_reason?: string | null;
            /** @description Where the entry came from. */
            source: components["schemas"]["AcpAgentSource"];
            status: components["schemas"]["AcpAgentStatus"];
            /** @description The version of the index where it is newer than the installed one. */
            upgrade_version?: string | null;
        };
        /**
         * @description Where one registry entry came from: an agent of the ACP registry index,
         *     or an `[[acp_agents]]` entry of the daemon config.
         * @enum {string}
         */
        AcpAgentSource: "registry" | "config";
        /** @enum {string} */
        AcpAgentStatus: "ready" | "rejected" | "not_installed";
        /** @description Required and optional ACP capabilities measured by discovery. */
        AcpCapabilitiesDto: {
            model: boolean;
            protocol_v1: boolean;
            session_load: boolean;
            session_new: boolean;
            stdio: boolean;
            thought_level: boolean;
        };
        /**
         * @description An optional ACP capability missing from an otherwise usable agent.
         * @enum {string}
         */
        AcpDegradation: "no_efforts" | "no_restart_resume";
        /** @description What a turn or a subagent did, counted. */
        ActivityDto: {
            /**
             * Format: int64
             * @description Cancelled calls.
             */
            cancelled: number;
            /**
             * Format: int64
             * @description Failed calls.
             */
            failed: number;
            /**
             * Format: int64
             * @description The distinct paths of completed edit, delete and move calls.
             */
            files_changed: number;
            /**
             * Format: int64
             * @description Tool calls and subagents.
             */
            steps: number;
            /** Format: int64 */
            subagents: number;
            /** Format: int64 */
            thoughts: number;
            /** Format: int64 */
            tool_calls: number;
        };
        /**
         * @description One agent to staff on a task: the column it works, the skills it loads,
         *     and what it is to run on.
         *
         *     The model is written `<agent>:<model>`: the id of an agent in the ACP
         *     registry, and after the `:` one model of it. Both halves are required — a
         *     model is required, and no agent default stands in for one — and a string
         *     naming no registry agent is refused: nothing here derives one from the
         *     other.
         */
        AgentAssignment: {
            /**
             * @description What to tell this agent beyond the task itself. Omitted = the task is
             *     the whole of it.
             */
            brief?: string | null;
            /**
             * @description The reasoning effort to run that model at, one of the efforts
             *     `GET /v1/models` lists for it; anything else is refused. Omitted (or
             *     "default") = whatever the agent runs the model at.
             * @example high
             */
            effort?: string | null;
            /**
             * @description What this agent runs on, `<agent>:<model>`. Required; the empty
             *     string and the word "default" are refused.
             * @example codex-acp:o3
             */
            model: string;
            /**
             * @description The names of the skills this agent loads, in the order they reach it.
             *     Omitted or empty = the column's own skills, or none for a task with
             *     no workflow. A name no skill answers
             *     to is refused.
             * @example [
             *       "coding",
             *       "documentation"
             *     ]
             */
            skills?: string[];
            /**
             * @description The id of the workflow column this agent works, one of the goal's
             *     columns. A task takes one agent per column, and a column named twice
             *     is refused. Omitted only for the one agent of a task with no workflow.
             */
            step?: string | null;
        };
        /**
         * @description How one registry agent is launched, shared by every session that runs on
         *     it.
         */
        AgentConfigDto: {
            /** @description The id of the agent in the ACP registry (`GET /v1/acp-agents`). */
            agent_id: string;
            /**
             * @description What Ariadne ships for this agent: what restoring the defaults writes
             *     back — a client resets by sending these back as `extra_flags`. An ACP
             *     agent ships with no flags, so this is empty.
             */
            default_flags: string[];
            /**
             * @description Argv flags appended to the agent's registry command on every spawn and
             *     resume.
             */
            extra_flags: string[];
        };
        AgentEventDto: {
            created_at: string;
            id: string;
            /** @description e.g. session_start, post_tool_use, stop */
            kind: string;
            payload: unknown;
            session_id?: string | null;
            /**
             * @description The one-line gist of `payload`, built by the daemon from the event's
             *     own vocabulary rather than stored: an action and its subject for a tool
             *     call, the agent's own words where it left any, and `…` where nothing
             *     of it can be read.
             */
            summary: string;
            task_id?: string | null;
        };
        /**
         * @description An agent event as the domain stream carries it: everything of
         *     [`AgentEventDto`] but the payload, which reaches 1 MB. A client that wants
         *     the payload reads `GET /v1/events`.
         */
        AgentEventSummaryDto: {
            created_at: string;
            id: string;
            /** @description e.g. session_start, post_tool_use, stop */
            kind: string;
            session_id?: string | null;
            /** @description The one-line gist of the payload, as [`AgentEventDto::summary`]. */
            summary: string;
            task_id?: string | null;
        };
        /** @description The installed version of a registry agent. */
        AgentInstallDto: {
            installed_at: string;
            kind: components["schemas"]["AgentInstallKind"];
            version: string;
        };
        /**
         * @description How a registry agent installs: a build of its own, an npm package or a
         *     Python package.
         * @enum {string}
         */
        AgentInstallKind: "binary" | "npx" | "uvx";
        /** @enum {string} */
        AgentOperationAction: "install" | "upgrade";
        /**
         * @description One install or upgrade of an agent. A success clears it. A failure stays
         *     until the next operation of the agent or the next daemon start.
         */
        AgentOperationDto: {
            action: components["schemas"]["AgentOperationAction"];
            /** @description Why the operation failed. */
            error?: string | null;
            finished_at?: string | null;
            phase: components["schemas"]["AgentOperationPhase"];
            /**
             * Format: int64
             * @description The bytes of the archive so far, or null outside an archive download.
             */
            received_bytes?: number | null;
            started_at: string;
            state: components["schemas"]["AgentOperationState"];
            /**
             * Format: int64
             * @description The length of the archive, or null where the server gives none.
             */
            total_bytes?: number | null;
            /** @description The version that the operation installs. */
            version: string;
        };
        /** @enum {string} */
        AgentOperationPhase: "downloading" | "installing" | "probing";
        /** @enum {string} */
        AgentOperationState: "running" | "failed";
        /**
         * @description Body of `PUT /v1/acp-agents/installed`: every agent that the source
         *     installed, at the version that each host installs too.
         */
        AgentSetDto: {
            agents: components["schemas"]["AgentSetEntryDto"][];
        };
        /** @description One agent of the set. */
        AgentSetEntryDto: {
            /**
             * @description The entry of the ACP registry index at this version, with the
             *     distributions of all platforms.
             */
            entry: Record<string, never>;
            id: string;
            version: string;
        };
        AgentSetRowDto: {
            /** @description Why the agent is `blocked` or `failed`. */
            error?: string | null;
            id: string;
            state: components["schemas"]["AgentSetState"];
            /** @description The version of the set, or the installed one of a removal. */
            version: string;
        };
        /** @enum {string} */
        AgentSetState: "installed" | "custom" | "pending" | "removing" | "blocked" | "failed";
        /** @description How far a host is with the set that it took last. Empty where it has none. */
        AgentSetStatusDto: {
            /** @description Each agent of the set, then each removal that waits. */
            agents: components["schemas"]["AgentSetRowDto"][];
        };
        /**
         * @description What one staffed agent spent on a task, named the way a reader addresses
         *     it: an agent has no name of its own, so its column and its skills are what
         *     identify it.
         */
        AgentUsageDto: {
            agent_id: string;
            /** @description The skills the agent loads; empty only if the agent is gone. */
            skills: string[];
            /**
             * @description The column the agent works; null for an agent the task no longer
             *     staffs.
             */
            step?: string | null;
            usage: components["schemas"]["TokenUsageDto"];
        };
        /** @description One OpenAI-compatible AI gateway. The key itself never leaves the daemon. */
        AiGatewayDto: {
            /** @description Whether the gateway has a key. */
            api_key_set: boolean;
            /** @description The address the API paths are added to, with no trailing slash. */
            base_url: string;
            /** @description The ids of the models selected as coding models, in stored order. */
            coding_models: string[];
            created_at: string;
            name: string;
            updated_at: string;
        };
        /** @description One model a gateway lists. */
        AiGatewayModelDto: {
            /** @description Whether `model_type` is `decision`. */
            decision: boolean;
            /** @description Every other field the gateway gives the model, as it gives it. */
            details: {
                [key: string]: unknown;
            };
            id: string;
            /** @description The gateway's own `model_type`; null where it gives none. */
            model_type: string | null;
        };
        /** @description Body of `GET /v1/ai-gateways/{name}/models`. */
        AiGatewayModelsResponse: {
            items: components["schemas"]["AiGatewayModelDto"][];
        };
        /** @description The model that the AI permission mode asks. */
        AiModelInUseDto: {
            /** @description The name of the AI gateway. */
            gateway: string;
            /** @description The id of the model on that gateway. */
            model: string;
            source: components["schemas"]["AiModelSource"];
        };
        /**
         * @description Where the model that the AI permission mode asks comes from.
         * @enum {string}
         */
        AiModelSource: "own" | "default";
        /**
         * @description Whether the AI permission model can answer a request.
         * @enum {string}
         */
        AiPermissionsState: "disabled" | "ready" | "unavailable";
        /** @description The AI permission settings, and whether the model can answer now. */
        AiPermissionsStatusDto: {
            /**
             * Format: double
             * @description Danger at or below this value is allowed, 0 to 1.
             * @example 0.0201
             */
            allow_threshold: number;
            /**
             * Format: double
             * @description Danger at or above this value is denied, 0 to 1.
             * @example 0.6321
             */
            deny_threshold: number;
            /** @description Whether the model answers permission requests at all. */
            enabled: boolean;
            /** @description The AI gateway of the own selection; null where none is selected. */
            gateway: string | null;
            in_use: components["schemas"]["AiModelInUseDto"] | null;
            /** @description The model id of the own selection; null where none is selected. */
            model: string | null;
            state: components["schemas"]["AiPermissionsState"];
            /** @description Why the model cannot answer; null unless `state` is `unavailable`. */
            unavailable_reason: string | null;
        };
        /** @description The lines of one changed file that a step is about. */
        AnchorDto: {
            /**
             * Format: int32
             * @description The last line, never before the first.
             */
            end_line: number;
            /** @description The file, from the root of the repository. It is a file of the change. */
            path: string;
            side: components["schemas"]["AnchorSide"];
            /**
             * Format: int32
             * @description The first line, from 1.
             */
            start_line: number;
        };
        /**
         * @description The side of the change an anchor's lines are on.
         * @enum {string}
         */
        AnchorSide: "old" | "new";
        /**
         * @description Body of `POST /v1/sessions/{id}/questions/{question_id}/answer`.
         *     `content` is present with `accept` only.
         */
        AnswerQuestionRequest: {
            action: components["schemas"]["QuestionAction"];
            content?: Record<string, never> | null;
        };
        /** @description Body of `POST /v1/goals/{id}/plan/approve`. */
        ApprovePlanDocumentRequest: {
            /**
             * Format: int64
             * @description The revision to approve. It is the last one, and it has no problem.
             */
            revision: number;
        };
        /**
         * @description Body of `POST /v1/tasks/{id}/approve`: the user approves the step that the
         *     task waits on.
         */
        ApproveStepRequest: {
            /** @description What the next step's agent reads after the report of this step. */
            note?: string | null;
        };
        /** @description A task that the approval of a plan document created. */
        ApprovedPlanTask: {
            /** @description The id of the task. */
            id: string;
            /** @description The key of the task in the document. */
            key: string;
        };
        /**
         * @description Body of
         *     `PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-babysit`:
         *     whether Ariadne keeps a request by hand (babysitting-a-request-by-hand), the
         *     same shape as [`AskReviewRequest`].
         */
        AskBabysitRequest: {
            asked: boolean;
            /** @description The effort that model runs at; none for the agent's own. */
            effort?: string | null;
            /**
             * @description The model the keeper session runs on, `agent:model`: required to
             *     ask, and checked against the catalog as any pin is.
             */
            model?: string | null;
            /**
             * @description The skills the keeper session loads beside `pr-babysit`; skills a
             *     task agent is staffed on.
             */
            skills?: string[];
        };
        /**
         * @description Body of `PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-review`:
         *     whether Ariadne reviews a request (reviewing-a-request), regardless of its
         *     author.
         */
        AskReviewRequest: {
            asked: boolean;
            /** @description The effort that model runs at; none for the agent's own. */
            effort?: string | null;
            /**
             * @description The model the review runs on, `agent:model`: required to ask, and
             *     checked against the catalog as any pin is.
             */
            model?: string | null;
            /**
             * @description The skills the review loads beside `pr-reviewer`, which every review
             *     session loads; skills a task agent is staffed on.
             */
            skills?: string[];
        };
        /**
         * @description What kind of blocker an item is, in the one vocabulary every producer
         *     shares. `Unknown` is for a blocker a producer raises without reliable
         *     evidence of which of the other four it is — it is never grouped with
         *     another item, unknown or not (needs-attention, "Unknown items stay apart").
         * @enum {string}
         */
        AttentionCause: "access" | "quota" | "configuration" | "resource" | "unknown";
        /** @description One item on the Needs attention list. */
        AttentionItemDto: {
            /**
             * @description Every entity this blocker's affected work names. A grouped item
             *     (needs-attention, "Grouping on a reliable cause") lists every one of
             *     them here rather than splitting into an item per entity.
             */
            affected: components["schemas"]["AttentionSubjectDto"][];
            /**
             * @description Stable across a restart and across the same cause recurring: derived
             *     from the cause and what it shares rather than issued fresh, so the
             *     same blocker is the same row for as long as it stands.
             */
            id: string;
            /** @description Opaque identity of the current occurrence, stable across clients and restarts. */
            occurrence?: string;
            producer: components["schemas"]["AttentionProducer"];
            /**
             * @description The shared contract's `reason`: why this blocker exists, in the one
             *     vocabulary every producer draws from (`AttentionCause`).
             */
            reason: components["schemas"]["AttentionCause"];
            /** @description The one action that clears this item. */
            required_action: string;
            /** @description When this blocker was first observed, RFC 3339. */
            since: string;
            /** @description What is blocked and why, in one line. */
            summary: string;
            target: components["schemas"]["AttentionTarget"];
        };
        /** @description The whole list, as `GET /v1/attention` answers it. */
        AttentionListDto: {
            /**
             * @description False where a producer's read failed, so a partial list is never
             *     read as an all-clear: it still answers with whatever the other
             *     producers found.
             */
            complete: boolean;
            items: components["schemas"]["AttentionItemDto"][];
        };
        /**
         * @description Which producer raised an item — distinct from [`AttentionCause`], since
         *     a cause describes *why* a blocker exists and a later producer (an
         *     agent's own request, a pull request's next step) may share none of
         *     recovery's causes, or raise `unknown` for a reason a client still needs
         *     to tell apart from recovery's.
         * @enum {string}
         */
        AttentionProducer: "recovery" | "agent_request" | "pull_request" | "approval";
        /**
         * @description Why a live agent session needs the user's attention.
         *
         *     Orthogonal to [`SessionStatus`]: a session waiting on a permission prompt
         *     is still `running` as far as its lifecycle goes, it just cannot make
         *     progress until someone looks at it.
         * @enum {string}
         */
        AttentionReason: "waiting_permission" | "waiting_input" | "waiting_user" | "agent_error" | "disconnected" | "stalled" | "exhausted";
        /** @description One entity an item's blocker affects. */
        AttentionSubjectDto: {
            /** @description The goal of a session subject that works on no task. */
            goal_id?: string | null;
            id: string;
            kind: components["schemas"]["AttentionSubjectKind"];
            /**
             * @description What to call it where there is room for one word more than the id —
             *     a task's title, a session's model.
             */
            label: string;
            /** @description The task a session subject works on. */
            task_id?: string | null;
        };
        /**
         * @description What an item is about: an entity whose work the blocker touches.
         * @enum {string}
         */
        AttentionSubjectKind: "goal" | "task" | "session" | "repository" | "pull_request";
        /**
         * @description Where opening an item takes a client. Opening a target never resolves
         *     the item on its own — only the thing the item names doing so does.
         */
        AttentionTarget: {
            /** @enum {string} */
            kind: "console";
            session_id: string;
        } | {
            /** @enum {string} */
            kind: "task";
            task_id: string;
        } | {
            goal_id: string;
            /** @enum {string} */
            kind: "goal";
        } | {
            /** @enum {string} */
            kind: "pull_request";
            pull_request_id: string;
        } | {
            /** @enum {string} */
            kind: "settings";
            section: string;
        };
        AuthorizeRemoteTaskRequest: {
            /**
             * @description The move that made the copy the source authorizes (hosts). A worker
             *     refuses the authorization of another copy.
             */
            move_id?: string | null;
            /** Format: int64 */
            revision: number;
        };
        /**
         * @description Body of `PUT /v1/models/batch`: ranks and enabled flags for several
         *     models, applied together. Like the sync push it takes ids that this
         *     daemon's catalog does not carry — a model only a remote host discovered.
         */
        BatchUpdateModelsRequest: {
            /** @description One entry per model, as `<agent>:<model>`. Must not be empty. */
            models: components["schemas"]["SyncModelEntry"][];
        };
        /** @description Answer of `PUT /v1/models/batch`. */
        BatchUpdateModelsResponse: {
            /** @description The resulting state of each requested model, in request order. */
            models: components["schemas"]["UpdatedModelDto"][];
        };
        /** @description A binary as the daemon can — or cannot — find it. */
        BinaryDto: {
            /**
             * @description Whether it holds credentials for the service it speaks to, for the
             *     binaries that hold any: `gh auth status`, asked of the daemon's own
             *     environment because that is where the polling
             *     runs. `None` for a binary with nothing to sign in to — git — and for
             *     one that was not found to ask.
             *
             *     The distinction it exists for is the one that used to be invisible: a
             *     `gh` that is installed and signed out answers every poll of a pull
             *     request with a failure, and a task published to a forge is then
             *     watched by nothing.
             */
            authenticated?: boolean | null;
            /**
             * @description Executable name as it is looked up on PATH ("git", "gh").
             * @example git
             */
            name: string;
            /** @description Absolute path, when it was found. */
            path?: string | null;
            /**
             * @description First line of its version output, when it answered in time. A binary
             *     that is found but does not answer keeps its path and no version.
             */
            version?: string | null;
        };
        /**
         * @description The method used to install this daemon's version on the inspected machine.
         * @enum {string}
         */
        BinaryMethod: "release" | "source_build";
        /** @description Binaries on the daemon machine, or assets from an explicitly selected release. */
        BinarySource: {
            /** @enum {string} */
            kind: "daemon";
        } | {
            cli: string;
            daemon: string;
            /** @enum {string} */
            kind: "local";
        } | {
            /** @enum {string} */
            kind: "release";
            repository: string;
            tag: string;
        } | {
            current: string;
            /** @enum {string} */
            kind: "installed_release";
            prefix: string;
            repository: string;
            tag: string;
        };
        /**
         * @description A clone of a forge repository into `~/workspace/<name>` of the daemon's
         *     user, and its registration. A host takes it from the sync of a
         *     repository it has no checkout of (hosts, "Clone of a missing repository").
         */
        CloneRepositoryRequest: {
            /** @description The branch to check out and register. */
            base_branch: string;
            /** @description The forge host of the repository, such as `github.com`. */
            forge_host: string;
            /**
             * @description `known_hosts` lines for the SSH host of `url`. Only the clone and the
             *     later fetches of its checkout trust them, through
             *     `.git/ariadne-known-hosts` and `core.sshCommand`. The daemon writes no
             *     `known_hosts` file of the user.
             */
            known_hosts?: string | null;
            landing?: components["schemas"]["Landing"] | null;
            /** @description The repository name: the last part of the destination. */
            name: string;
            owner: string;
            specification?: components["schemas"]["SpecificationTool"] | null;
            /**
             * @description The Git remote URL to clone from. It must name the forge repository
             *     below, over the network: no local path or `file://` URL.
             * @example git@github.com:acme/widgets.git
             */
            url: string;
        };
        CommandDetailDto: {
            /** @description The whole command, else the call's title. */
            command: string;
            /** @description The working directory, where the input names one. */
            cwd?: string | null;
            /** Format: int64 */
            exit_code?: number | null;
            /** @description What the command gave back, as far as it ran. */
            output?: string | null;
            /** @description The signal that ended the command, where the agent names one. */
            signal?: string | null;
            /** @description The output was longer than a detail carries: `output` holds its end. */
            truncated: boolean;
        };
        /** @description A slash command the agent offers. */
        CommandDto: {
            description: string;
            /** @description What its argument is, where the agent says. */
            hint?: string | null;
            /** @description The name, without its `/`. */
            name: string;
        };
        /** @enum {string} */
        CompactionStatus: "running" | "completed" | "failed";
        /** @description The agent compacting its context. */
        CompactionStepDto: {
            compaction_id: string;
            created_at: string;
            error?: string | null;
            id: string;
            lane: string;
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            status: components["schemas"]["CompactionStatus"];
            summary: components["schemas"]["ContentBlockDto"][];
            turn_id: string;
        };
        /**
         * @description Body of `POST /v1/goals/{id}/complete`: the orchestrator says the goal is
         *     done. Its call, not the user's, and it carries nothing — every task being
         *     finished or cancelled is the whole of the argument, and the daemon checks
         *     that itself.
         */
        CompleteGoalRequest: Record<string, never>;
        /**
         * @description Body of `POST /v1/tasks/{id}/step/complete`: the current column's agent
         *     hands the task to the next column, or finishes it from the last one.
         */
        CompleteStepRequest: {
            /**
             * @description The commit the task landed as, which the `merged` gate checks, and the
             *     `landed` gate of a task that lands by a squash merge.
             */
            merge_commit?: string | null;
            /**
             * @description The task has nothing to land: its work is on the base branch
             *     already. The column's gate then passes only where the task branch
             *     holds no commit past the base and the worktree is clean.
             */
            no_change?: boolean;
            /** @description What the next column's agent is briefed with. */
            reason: string;
        };
        /** @description One ACP session config option, such as the model or the effort. */
        ConfigOptionDto: {
            /** @description The ACP category, such as `model` or `thought_level`. */
            category?: string | null;
            current_value?: string | null;
            description?: string | null;
            id: string;
            name: string;
            values: components["schemas"]["ConfigValueDto"][];
        };
        /** @description The worker's effective live settings and pending registry changes. */
        ConfigSyncDto: {
            configuration: components["schemas"]["PortableConfigDto"];
            error?: string | null;
            skipped_agents?: components["schemas"]["SkippedAgentDto"][];
            state: components["schemas"]["SyncState"];
        };
        ConfigValueDto: {
            description?: string | null;
            name: string;
            value: string;
        };
        /**
         * @description Body of `POST /v1/sessions/{id}/console/cancel`. Omitted, or omitting
         *     `subagent_id`, cancels the session's own running turn, as before
         *     (acp-runtime). Naming a child cancels that child's turn instead, and is
         *     refused with `409` where the child is unknown, has already ended, or never
         *     advertised the capability.
         */
        ConsoleCancelRequest: {
            subagent_id?: string | null;
        };
        /** @description What `GET /v1/sessions/{id}/console/files` answers. */
        ConsoleFilesDto: {
            /**
             * @description Relative to the working directory of the session, the best match
             *     first: at most 50. A directory ends in `/`.
             */
            paths: string[];
        };
        /**
         * @description Body of `POST /v1/sessions/{id}/console/input`.
         *
         *     While a permission request is pending, the text selects that request's
         *     option; otherwise it becomes a fresh `session/prompt`, sent at once or
         *     queued behind the turn still running. `delivery` can ask for the running
         *     turn to take the text instead.
         */
        ConsoleInputRequest: {
            /** @description The images and files that go with the text, in order: at most 8. */
            attachments?: components["schemas"]["InputAttachment"][];
            /** @description What a turn that runs does with the text. A request without it queues. */
            delivery?: components["schemas"]["InputDelivery"];
            text: string;
        };
        /** @description Body of `POST /v1/sessions/{id}/console/login`. */
        ConsoleLoginRequest: {
            /** @description Null retries the blocked action after an external login. */
            method_id: string | null;
        };
        /**
         * @description One ACP content block. A block with bytes carries a `blob` URL, never
         *     the bytes.
         */
        ContentBlockDto: {
            text: string;
            /** @enum {string} */
            type: "text";
        } | {
            blob?: string | null;
            mime_type?: string | null;
            /** @enum {string} */
            type: "image";
            uri?: string | null;
        } | {
            blob?: string | null;
            mime_type?: string | null;
            /** @enum {string} */
            type: "audio";
        } | {
            blob?: string | null;
            mime_type?: string | null;
            text?: string | null;
            /** @enum {string} */
            type: "resource";
            uri: string;
        } | {
            mime_type?: string | null;
            name: string;
            /** Format: int64 */
            size?: number | null;
            title?: string | null;
            /** @enum {string} */
            type: "resource_link";
            uri: string;
        };
        /** @description The context window position the agent last reported. */
        ContextWindowDto: {
            /** Format: int64 */
            size: number;
            /** Format: int64 */
            used: number;
        };
        CostDto: {
            /** Format: double */
            amount: number;
            currency: string;
        };
        /** @description Body of `POST /v1/ai-gateways`. */
        CreateAiGatewayRequest: {
            api_key?: string | null;
            /** @description An `http` or `https` URL, for example `http://127.0.0.1:8000/v1`. */
            base_url: string;
            /** @description Letters, digits, `-` and `_`. */
            name: string;
        };
        CreateDashboardRequest: {
            document: unknown;
            name: string;
        };
        /**
         * @description What a daemon sends to make the goal of its far task on this one (hosts).
         *     Nobody else creates a goal: each piece of work is a task (`POST /v1/tasks`).
         */
        CreateGoalRequest: {
            /**
             * @description The branch every task of the goal starts from and lands on, one that
             *     the checkout has. Omitted or null = the base branch of the repository,
             *     as it is at each use. It cannot change once the goal is created.
             * @example feature/search
             */
            base_branch?: string | null;
            description?: string;
            /**
             * @description The reasoning effort to run that model at, one of the efforts `GET
             *     /v1/models` lists for it; anything else is refused. Omitted (or
             *     "default") = whatever the agent runs the model at.
             * @example high
             */
            effort?: string | null;
            issue_url?: string | null;
            /**
             * @description The goal of the daemon that sends the work. The goal made here is
             *     active, receives tasks and has no local orchestrator. Where an `active` goal linked to the same origin goal exists, the
             *     answer is `200` with that goal.
             */
            linked: components["schemas"]["LinkedGoalDto"];
            /**
             * @description What the orchestrator runs on, `<agent>:<model>` — the id of an agent
             *     in the ACP registry and, after the `:`, the model of it:
             *     `codex-acp:gpt-5.3-codex`, `opencode:ollama/llama3:8b`. Required —
             *     a model is required, and no agent default stands in for one. The model
             *     half is free text, handed to that agent as typed; a string naming no
             *     registry agent is refused, and so are the empty string and the word
             *     "default".
             * @example codex-acp:gpt-5.3-codex
             */
            model: string;
            /** @description Id of a registered repository (`POST /v1/repositories`). */
            repository_id: string;
            /** @description Omit or leave blank to start with a title from the description. */
            title?: string | null;
            /**
             * @description The workflow every task of the goal runs on, a name of the catalog
             *     (`GET /v1/workflows`). Omitted = the repository's default.
             *     It cannot change once the goal is created.
             */
            workflow?: string | null;
        };
        CreateHost: {
            color?: components["schemas"]["HostColor"] | null;
            endpoint: string;
            icon?: string | null;
            name: string;
            remote?: string | null;
        };
        /** @description Repeatable creation of a blocked worker draft. Use PATCH /v1/tasks/{id} to edit it. */
        CreateRemoteTaskRequest: {
            agents: components["schemas"]["AgentAssignment"][];
            /** @description The named base to fetch on the worker. None uses its repository base. */
            base_branch?: string | null;
            description?: string;
            /** @description The issue that the task came from. Needs `task-tree-v1`. */
            issue_url?: string | null;
            landing?: components["schemas"]["Landing"] | null;
            moved?: components["schemas"]["RemoteTaskMove"] | null;
            parent?: components["schemas"]["RemoteTaskParent"] | null;
            repo_id: string;
            /** @description Source identity for goal-less work. Goal work uses source_goal.daemon_id. */
            source_daemon_id?: string | null;
            source_goal?: components["schemas"]["SourceGoalReference"] | null;
            title: string;
            /** @description The first agent session of a provisionally titled standalone task. */
            title_session_id?: string | null;
            title_source?: string | null;
            /**
             * @description The daemon ID of the worker that the source sends the draft of a
             *     create to. Another worker behind the endpoint refuses it with `409`
             *     and makes no copy. A move names its worker in `moved`. Needs
             *     `task-tree-v1`.
             */
            worker_id?: string | null;
            workflow: components["schemas"]["TaskWorkflowContext"];
        };
        CreateRepositoryRequest: {
            auto_merge?: boolean | null;
            /** @description Omit for the repo's currently checked-out branch. */
            base_branch?: string | null;
            /**
             * @description The workflow a new goal in this repository runs on where its request
             *     names none. Omit for `specification`.
             */
            default_workflow?: string | null;
            description?: string | null;
            forge?: components["schemas"]["ForgeUpdate"] | null;
            landing?: components["schemas"]["Landing"] | null;
            /**
             * @description Absolute path of an existing git work tree.
             * @example /home/me/dev/ariadne
             */
            path: string;
            permission_mode?: components["schemas"]["PermissionMode"] | null;
            specification?: components["schemas"]["SpecificationTool"] | null;
        };
        CreateSkillRequest: {
            /**
             * @description The whole `SKILL.md`, frontmatter included. A skill of the user's own
             *     has no shipped text behind it, so it carries its own.
             */
            document: string;
            /**
             * @description Kebab-case, and free: a name Ariadne already ships is refused.
             * @example api-design
             */
            name: string;
            scope?: components["schemas"]["SkillScope"] | null;
        };
        /** @description Create user-owned local work with its own saved columns. */
        CreateStandaloneTaskRequest: {
            /**
             * @description One agent for each step and each member of the workflow that takes one.
             *     A step with a `session` takes none, and so do the steps of a subflow.
             */
            agents: components["schemas"]["AgentAssignment"][];
            /**
             * @description The branch the task starts from and lands on, one that the checkout
             *     has. Omitted or null = the base branch of the repository, as it is at
             *     each use. It cannot change once the task is created.
             * @example release/2.1
             */
            base_branch?: string | null;
            /**
             * @description Ids of the subtasks of the same parent that must finish before this
             *     one starts. Only a subtask takes dependencies here.
             */
            depends_on?: string[];
            description?: string;
            /**
             * @description The host to run the task on: `local` for this daemon, else a `ready`
             *     host of `GET /v1/hosts`. Omitted = the daemon places the task on the
             *     best eligible host when the task can start. A task whose workflow has a
             *     step with a `subflow` then runs on this daemon, and each of its
             *     subtasks is placed. With a host, the whole tree runs on that host: a
             *     subtask of a task on a far host names no other one.
             */
            host?: string | null;
            /**
             * @description The issue that the task comes from. Its first agent is told to close it
             *     with the landing. A subtask takes none.
             * @example https://github.com/acme/widgets/issues/12
             */
            issue_url?: string | null;
            /**
             * @description The task that this one is a subtask of. The parent is `in_progress`
             *     on a fan-out step; the subtask runs the subflow of that step, lands
             *     by `merge` on the branch of the parent, and takes no `workflow`,
             *     `repo_id`, `base_branch` or `issue_url` of its own. Its title is
             *     required.
             */
            parent_id?: string | null;
            /**
             * @description The fan-out step of the parent that the subtask belongs to. Omitted
             *     = the step that the parent is on.
             */
            parent_step?: string | null;
            /**
             * @description The repository of the task. Required for a task with no parent. A
             *     subtask works in the repository of its parent, and a create that
             *     names one beside `parent_id` is refused.
             */
            repo_id?: string | null;
            /** @description Omit or leave blank to start with a title from the description. */
            title?: string | null;
            /**
             * @description The workflow the task runs. Omitted or null = the default workflow of
             *     the repository. It cannot change once the task is created.
             */
            workflow?: string | null;
        };
        CreateTaskRequest: {
            /**
             * @description The agents to staff: one per column of the goal's workflow, each with
             *     its own model. A column left out is refused by its name.
             */
            agents: components["schemas"]["AgentAssignment"][];
            /** @description Task ids this task depends on. */
            depends_on?: string[];
            description?: string;
            /**
             * @description The host to run the task on: `local` for this daemon, else a `ready`
             *     host of `GET /v1/hosts`. Omitted = the daemon places the task on the
             *     best eligible host when the task can start; a task with an `origin_task_id` stays on this
             *     daemon. New remote tasks become worker drafts during planning. The
             *     source authorizes execution after the approval and the dependencies.
             * @example worker
             */
            host?: string | null;
            /**
             * @description On a linked goal only: the id of the far task on the goal's daemon
             *     that this task runs. The goal holds one task for each. A repeated
             *     create answers `200` with the task the goal already holds.
             */
            origin_task_id?: string | null;
            /** @description Repository id. Defaults to the goal's repository. */
            repo_id?: string | null;
            title: string;
        };
        CreateWorkflowRequest: {
            /** @description The whole workflow document, in YAML. Its `name` must equal `name`. */
            document: string;
            /**
             * @description Kebab-case, and free: a name Ariadne already ships is refused.
             * @example my-workflow
             */
            name: string;
        };
        /** @description The daemon's own environment, as `ariadne doctor` renders it. */
        DaemonReportDto: {
            /**
             * @description Every registry ACP agent and its cached discovery result: the agents
             *     a session can be spawned on.
             */
            acp_agents?: components["schemas"]["AcpAgentDto"][];
            db: components["schemas"]["PathStateDto"];
            /** @description Home directory the daemon resolved, and the socket it listens on. */
            home: string;
            /** @description The daemon's `PATH`, the one every agent and git lookup uses. */
            path?: string | null;
            place?: components["schemas"]["PlaceDto"] | null;
            socket_path: string;
            /**
             * @description The other binaries the daemon runs: git, without which no worktree can
             *     be cut at all, and the forge CLI `gh`, which is what a published
             *     task is watched through, and `node` and `npx`, which run the pinned
             *     OpenSpec.
             */
            tools: components["schemas"]["BinaryDto"][];
            /** @example 0.1.0 */
            version: string;
            worktree_root: components["schemas"]["PathStateDto"];
        };
        DashboardDto: {
            builtin: boolean;
            created_at: string;
            document: unknown;
            document_is_default: boolean;
            name: string;
            updated_at: string;
        };
        /** @description Default decision model. Both fields are null when no default is set. */
        DecisionModelDto: {
            gateway: string | null;
            model: string | null;
        };
        /** @description Payload of the deletion events: the id of the gone entity. */
        DeletedDto: {
            id: string;
        };
        /** @description `POST /v1/forge/detect`: the checkout to probe. */
        DetectForgeRequest: {
            /**
             * @description Absolute path of the checkout to probe.
             * @example /home/me/dev/ariadne
             */
            path: string;
        };
        DiffDetailDto: {
            files: components["schemas"]["DiffFileDto"][];
        };
        /** @description The change of one file. */
        DiffFileDto: {
            /** @description The language of the file, by its extension. */
            language?: string | null;
            /** @description The text after the change: none where the agent sent a patch. */
            new_text?: string | null;
            /**
             * @description The text before the change: none for a new file, or where the agent
             *     sent a patch.
             */
            old_text?: string | null;
            path: string;
            /** @description The change as a unified diff under its file header. */
            unified: string;
        };
        DiffStatDto: {
            /** Format: int64 */
            added: number;
            /** Format: int64 */
            files: number;
            /** Format: int64 */
            removed: number;
        };
        /**
         * @description One domain event. Serialized as `{"event": "<kind>", "data": <payload>}`;
         *     on the SSE wire the kind becomes the `event:` field and the payload alone
         *     the `data:` field.
         */
        DomainEvent: {
            data: unknown;
            /** @enum {string} */
            event: "attention_changed";
        } | {
            data: components["schemas"]["GoalDto"];
            /** @enum {string} */
            event: "goal_created";
        } | {
            /** @description Covers status changes: approval of the plan, cancel, completion. */
            data: components["schemas"]["GoalDto"];
            /** @enum {string} */
            event: "goal_updated";
        } | {
            /** @description A terminal goal was deleted, its tasks with it. */
            data: components["schemas"]["DeletedDto"];
            /** @enum {string} */
            event: "goal_deleted";
        } | {
            /** @description A new revision of a goal's plan document was saved (plan-documents). */
            data: components["schemas"]["PlanDocumentDto"];
            /** @enum {string} */
            event: "plan_document_updated";
        } | {
            data: components["schemas"]["TaskDto"];
            /** @enum {string} */
            event: "task_created";
        } | {
            /** @description Covers status transitions, edits, stall flags and worktree changes. */
            data: components["schemas"]["TaskUpdatedDto"];
            /** @enum {string} */
            event: "task_updated";
        } | {
            /** @description A task that ended was deleted, its sessions with it. */
            data: components["schemas"]["TaskDeletedDto"];
            /** @enum {string} */
            event: "task_deleted";
        } | {
            /**
             * @description Covers commits made in the task's worktree: the branch head moved, so
             *     the task's diff against its base is no longer the one a client holds.
             */
            data: components["schemas"]["TaskBranchDto"];
            /** @enum {string} */
            event: "task_branch_updated";
        } | {
            data: components["schemas"]["SessionDto"];
            /** @enum {string} */
            event: "session_created";
        } | {
            /** @description Covers status changes: kill, resume, exit, activity. */
            data: components["schemas"]["SessionDto"];
            /** @enum {string} */
            event: "session_updated";
        } | {
            /**
             * @description An agent event the ACP runtime recorded, without its payload: read the
             *     whole event from `GET /v1/events`.
             */
            data: components["schemas"]["AgentEventSummaryDto"];
            /** @enum {string} */
            event: "agent_event";
        } | {
            data: components["schemas"]["SkillDto"];
            /** @enum {string} */
            event: "skill_created";
        } | {
            data: components["schemas"]["SkillDto"];
            /** @enum {string} */
            event: "skill_updated";
        } | {
            data: components["schemas"]["DeletedDto"];
            /** @enum {string} */
            event: "skill_deleted";
        } | {
            data: components["schemas"]["WorkflowDto"];
            /** @enum {string} */
            event: "workflow_created";
        } | {
            data: components["schemas"]["WorkflowDto"];
            /** @enum {string} */
            event: "workflow_updated";
        } | {
            data: components["schemas"]["DeletedDto"];
            /** @enum {string} */
            event: "workflow_deleted";
        } | {
            data: components["schemas"]["DashboardDto"];
            /** @enum {string} */
            event: "dashboard_created";
        } | {
            data: components["schemas"]["DashboardDto"];
            /** @enum {string} */
            event: "dashboard_updated";
        } | {
            data: components["schemas"]["DashboardDto"];
            /** @enum {string} */
            event: "dashboard_deleted";
        } | {
            data: components["schemas"]["RepositoryDto"];
            /** @enum {string} */
            event: "repository_created";
        } | {
            data: components["schemas"]["RepositoryDto"];
            /** @enum {string} */
            event: "repository_updated";
        } | {
            data: components["schemas"]["DeletedDto"];
            /** @enum {string} */
            event: "repository_deleted";
        } | {
            /**
             * @description The AI permission settings or the state of its install moved
             *     (the-ai-permission-mode).
             */
            data: components["schemas"]["AiPermissionsStatusDto"];
            /** @enum {string} */
            event: "ai_permissions_updated";
        } | {
            data: components["schemas"]["LearnedPermissionDto"];
            /** @enum {string} */
            event: "learned_permission_created";
        } | {
            data: components["schemas"]["LearnedPermissionDto"];
            /** @enum {string} */
            event: "learned_permission_updated";
        } | {
            data: components["schemas"]["LearnedPermissionDto"];
            /** @enum {string} */
            event: "learned_permission_deleted";
        } | {
            /** @description The forge settings or the tunnel state moved (webhooks-and-tunnel). */
            data: components["schemas"]["ForgeTunnelDto"];
            /** @enum {string} */
            event: "forge_settings_updated";
        } | {
            /**
             * @description The open issues of one repository moved on its forge (issues-and-goals):
             *     read them again from `GET /v1/repositories/{id}/issues`.
             */
            data: components["schemas"]["IssuesChangedDto"];
            /** @enum {string} */
            event: "issues_changed";
        } | {
            /**
             * @description The requests of one repository moved: on its forge, or in what
             *     Ariadne keeps of them (pull-requests). Read them again; they are the
             *     forge's.
             */
            data: components["schemas"]["PullRequestsChangedDto"];
            /** @enum {string} */
            event: "pull_requests_changed";
        } | {
            /** @description A host's status, endpoint or error changed (hosts). */
            data: components["schemas"]["HostDto"];
            /** @enum {string} */
            event: "host_updated";
        } | {
            /** @description A host was removed from the settings database (hosts). */
            data: components["schemas"]["HostDto"];
            /** @enum {string} */
            event: "host_deleted";
        } | {
            /** @description An AI gateway was added or changed (ai-gateways). */
            data: components["schemas"]["AiGatewayDto"];
            /** @enum {string} */
            event: "ai_gateway_updated";
        } | {
            data: components["schemas"]["DecisionModelDto"];
            /** @enum {string} */
            event: "decision_model_updated";
        } | {
            /** @description An AI gateway was removed (ai-gateways): the row that is gone. */
            data: components["schemas"]["AiGatewayDto"];
            /** @enum {string} */
            event: "ai_gateway_deleted";
        } | {
            /** @description A source daemon pushed a new fleet state to this host (daemon-link). */
            data: components["schemas"]["FleetStateDto"];
            /** @enum {string} */
            event: "fleet_updated";
        } | {
            /**
             * @description An operation, the installed version or the newer version of an agent
             *     changed (agent-install).
             */
            data: components["schemas"]["AcpAgentDto"];
            /** @enum {string} */
            event: "acp_agent_updated";
        } | {
            /** @description An explanation of a change started or ended (explanations). */
            data: components["schemas"]["ExplanationDto"];
            /** @enum {string} */
            event: "explanation_updated";
        } | {
            /**
             * @description The ranking of the unranked models started, got an answer or ended
             *     (models-effort-and-pins).
             */
            data: components["schemas"]["ModelRankingDto"];
            /** @enum {string} */
            event: "model_ranking_updated";
        };
        /**
         * @description One reasoning effort an entry can be run at: the name it is passed by, and
         *     what spending it buys.
         *
         *     At most one effort of a model is the `default`: what its agent runs it at
         *     when a task pins no effort at all. None of them are where the agent has no
         *     default to name.
         */
        EffortDto: {
            /** @description Whether this is what the agent runs the model at when none is passed. */
            default: boolean;
            /**
             * @description What spending this effort buys, where the agent describes it. `null`
             *     where nothing knows.
             */
            description?: string | null;
            /** @example high */
            id: string;
        };
        /** @description Wire envelope for every non-2xx response. */
        ErrorBody: {
            error: components["schemas"]["ErrorDetail"];
        };
        ErrorDetail: {
            /**
             * @description Stable machine-readable code, e.g. `task_not_found`, `illegal_transition`.
             * @example task_not_found
             */
            code: string;
            /**
             * @description Structured detail of the refusal, where the code carries more than a
             *     sentence — `workflow_invalid`'s `line`, for one. Boxed so the common
             *     case, no details, costs the error envelope one pointer rather than
             *     the size of the largest `serde_json::Value` variant.
             */
            details?: unknown;
            /** @description Human-readable description. */
            message: string;
        };
        ErrorStepDto: {
            created_at: string;
            /**
             * @description The advisory diagnosis of the error (advisory-failure-diagnosis), once
             *     one arrived.
             */
            diagnosis?: string | null;
            id: string;
            lane: string;
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            text: string;
            turn_id: string;
        };
        /**
         * @description Body of `POST /v1/pull-requests/{id}/comments/{comment_id}/escalate`:
         *     why the request's keeping agent hands the thread to a human.
         */
        EscalateCommentRequest: {
            reason: string;
        };
        /**
         * @description Which end of the recorded events a page of `GET /v1/events` is taken from.
         * @enum {string}
         */
        EventOrder: "asc" | "desc";
        /** @description One explanation of a change. */
        ExplanationDto: {
            created_at: string;
            /** @description The effort it ran at, or none for the agent's own. */
            effort?: string | null;
            ended_at?: string | null;
            /** @description Why it failed. */
            error?: string | null;
            /** @description The head of the change at the start, which `new` lines are lines of. */
            head_sha: string;
            id: string;
            /**
             * @description The model it ran on, `<agent>:<model>`. Empty from a host that keeps
             *     none.
             */
            model: string;
            /** @description The explainer session. */
            session_id: string;
            status: components["schemas"]["ExplanationStatus"];
            /** @description The steps in reading order; empty until the status is `done`. */
            steps: components["schemas"]["ExplanationStepDto"][];
            /** @description The task or the pull request it explains. */
            subject_id: string;
            subject_kind: components["schemas"]["ExplanationSubjectKind"];
        };
        /**
         * @description Where an explanation stands.
         * @enum {string}
         */
        ExplanationStatus: "running" | "done" | "failed";
        /** @description One step of a walkthrough. */
        ExplanationStepDto: {
            /** @description The lines the step is about, or none for a step about the whole. */
            anchors: components["schemas"]["AnchorDto"][];
            /** @description Markdown. */
            body: string;
            title: string;
        };
        /**
         * @description What an explanation is of.
         * @enum {string}
         */
        ExplanationSubjectKind: "task" | "pull_request";
        /** @description Fail one unauthorized draft revision after a source dependency failure. */
        FailRemoteDependencyRequest: {
            operation_id: string;
            reason: string;
            /** Format: int64 */
            revision: number;
        };
        /**
         * @description Body of `POST /v1/tasks/{id}/step/fail`: the current column's agent hands
         *     the task back to the previous column, or fails it from the first one.
         */
        FailStepRequest: {
            /** @description What the previous column's agent is told to fix. */
            reason: string;
        };
        /** @description One check that failed on a request's head. */
        FailedCheckDto: {
            /**
             * @description The forge's own word for how it ended: `failure`, `cancelled` and
             *     the like.
             */
            conclusion: string;
            name: string;
            /** @description Where the forge shows the check's run; empty where it names none. */
            url: string;
        };
        FetchDetailDto: {
            text?: string | null;
            url?: string | null;
        };
        /** @description One file at the head of a change. A symlink's text is its target. */
        FileContentsDto: {
            /** @description A NUL byte stands in the first 8000 bytes. */
            binary: boolean;
            head_sha: string;
            path: string;
            /**
             * Format: int64
             * @description In bytes.
             */
            size: number;
            /**
             * @description Null where the file is binary or truncated. Bytes that are not UTF-8
             *     are replaced.
             */
            text?: string | null;
            /** @description The file is larger than 1 MiB. */
            truncated: boolean;
        };
        FileDetailDto: {
            language?: string | null;
            /**
             * Format: int64
             * @description The number of the first line of `text`.
             */
            line?: number | null;
            path?: string | null;
            /** @description The text read, without the agent's line-number prefixes. */
            text?: string | null;
        };
        /** @description One open goal of the source. */
        FleetGoalDto: {
            id: string;
            status: components["schemas"]["GoalStatus"];
            title: string;
        };
        /** @description One host as the source sees it. */
        FleetHostDto: {
            color?: components["schemas"]["HostColor"] | null;
            held: boolean;
            held_reason?: string | null;
            icon?: string | null;
            kind: components["schemas"]["HostKind"];
            name: string;
            pressure?: components["schemas"]["PressureLevel"] | null;
            status: components["schemas"]["HostStatus"];
            sync_state: components["schemas"]["SyncState"];
        };
        /** @description The source daemon that pushed a fleet state. */
        FleetSourceDto: {
            daemon_id: string;
            version: string;
        };
        /** @description The whole fleet state of one source, read-only on the host. */
        FleetStateDto: {
            goals: components["schemas"]["FleetGoalDto"][];
            hosts: components["schemas"]["FleetHostDto"][];
            /**
             * Format: int64
             * @description Grows by one with each new content of the source, and survives its
             *     restart: a newer state has a higher revision.
             */
            revision: number;
            source: components["schemas"]["FleetSourceDto"];
            tasks: components["schemas"]["FleetTaskDto"][];
            /** @description True where a goal or a task was left out for the size limit. */
            truncated: boolean;
            /** @description The name that the source gives the receiving host. */
            you: string;
        };
        /** @description The answer of `GET /v1/fleet`. */
        FleetStatesResponse: {
            /** @description One state for each source daemon, sorted by its daemon ID. */
            states: components["schemas"]["ReceivedFleetStateDto"][];
        };
        /** @description One task of the source, and the host that runs it. */
        FleetTaskDto: {
            goal_id?: string | null;
            /**
             * @description The host that runs the task as the source names it: `local` for the
             *     source.
             */
            host: string;
            id: string;
            status: components["schemas"]["TaskStatus"];
            title: string;
        };
        /**
         * @description What `POST /v1/forge/detect` answers: the forge a checkout's remote
         *     names, read the same way registration reads it. Null for a checkout with
         *     no usable forge remote.
         */
        ForgeDetectionDto: {
            /**
             * @description Lower-cased, like `owner` and `name`.
             * @example github.com
             */
            host: string;
            kind: components["schemas"]["ForgeKind"];
            name: string;
            owner: string;
            /** @description The remote it was read off, `origin` where there is one. */
            remote: string;
        };
        /** @description The forge a repository's remote is on, and whether Ariadne works with it. */
        ForgeDto: {
            enabled: boolean;
            /**
             * @description Lower-cased, like `owner` and `name`.
             * @example github.com
             */
            host: string;
            kind: components["schemas"]["ForgeKind"];
            /** @description The account the forge CLI is signed in as, stored on enable. */
            login?: string | null;
            name: string;
            owner: string;
            /**
             * Format: int32
             * @description Whole minutes between timer fetches, 1 to 60. Null means 5.
             */
            poll_interval_minutes?: number | null;
            /** @description The remote it was read off, `origin` where there is one. */
            remote: string;
            webhook: components["schemas"]["WebhookDto"];
            /**
             * @description Whether Ariadne registers a webhook for this repository. Off, the
             *     repository polls on its timer.
             */
            webhook_enabled: boolean;
        };
        /**
         * @description The forge a repository's remote is on (forge-integration): which CLI speaks
         *     to it. An enum, rather than an open string, so that a later forge is added
         *     as a new variant every match arm must answer for, not a string a caller
         *     could mistype.
         * @enum {string}
         */
        ForgeKind: "github";
        /**
         * @description The forge settings and the tunnel state, as `GET /v1/forge/tunnel` and
         *     `forge_settings_updated` carry them (webhooks-and-tunnel).
         */
        ForgeTunnelDto: {
            /** @description The switch: whether the daemon opens a tunnel. */
            enabled: boolean;
            /** @description Why the last attempt failed, while the tunnel is down. */
            error?: string | null;
            /**
             * @description The bound webhook listener address the tunnel forwards to.
             * @example 127.0.0.1:49152
             */
            listen?: string | null;
            /** @description When the tunnel entered its state. */
            since: string;
            state: components["schemas"]["TunnelState"];
            /** @description The public URL while the tunnel is up. */
            url?: string | null;
        };
        /** @description A change to the forge integration; absent fields stay unchanged. */
        ForgeUpdate: {
            enabled?: boolean | null;
            /**
             * Format: int32
             * @description Whole minutes between timer fetches, 1 to 60; null resets to the
             *     default. Absent = unchanged.
             */
            poll_interval_minutes?: number | null;
            /** @description Turn the webhook of this repository on or off. */
            webhook?: boolean | null;
        };
        GenericDetailDto: {
            /** @description The call's content blocks. A block with bytes carries a `blob` URL. */
            content: components["schemas"]["ContentBlockDto"][];
        };
        GoalDto: {
            /**
             * @description The base in effect: the base branch that the create of the goal named,
             *     else the base branch of `repository` as it stands now. Empty only from
             *     a daemon of an older release, which sends none.
             * @example main
             */
            base_branch: string;
            created_at: string;
            description: string;
            /**
             * @description The reasoning effort that model is run at, pinned like `model`. None =
             *     whatever the agent runs it at on its own.
             * @example high
             */
            effort?: string | null;
            id: string;
            issue_url?: string | null;
            linked?: components["schemas"]["LinkedGoalDto"] | null;
            /**
             * @description What the orchestrator runs on, `<agent>:<model>`: the registry agent
             *     and, after the `:`, the model of it.
             * @example claude-acp:claude-opus-5
             */
            model: string;
            /** @description Whether this goal has an orchestrator for its lifetime. */
            orchestrated: boolean;
            /** @description The registered repository of the goal, as it stands now. */
            repository: components["schemas"]["RepositoryDto"];
            status: components["schemas"]["GoalStatus"];
            /**
             * @description The columns of that workflow as they were when the goal was created:
             *     a later edit of the catalog reaches later goals alone.
             */
            steps: components["schemas"]["WorkflowStepDto"][];
            title: string;
            /** @description Where the title came from when the user omitted it. */
            title_source?: string | null;
            updated_at: string;
            /** @description What the agents of this goal have spent between them. */
            usage: components["schemas"]["GoalUsageDto"];
            /**
             * @description The workflow every task of the goal runs on, chosen when the goal was
             *     created.
             */
            workflow: string;
        };
        /**
         * @description Goal lifecycle status.
         * @enum {string}
         */
        GoalStatus: "planning" | "active" | "completed" | "cancelled";
        /**
         * @description What a goal cost, by the seat that spent it, and by the agent of every
         *     column of every task under it.
         */
        GoalUsageDto: {
            /**
             * @description One entry per agent of every task of the goal that has a session,
             *     task by task and column by column.
             */
            agents: components["schemas"]["AgentUsageDto"][];
            /** @description The orchestrator's sessions, which belong to no task. */
            orchestrator: components["schemas"]["TokenUsageDto"];
            /** @description Every session of the goal summed, the orchestrator's included. */
            total: components["schemas"]["TokenUsageDto"];
        };
        /** @description Response of `GET /v1/health`. */
        HealthResponse: {
            /**
             * Format: int32
             * @description The process that answered. A daemon from before this field sends
             *     none: a worker update tells by it whether the service's own process
             *     answers (hosts).
             */
            pid?: number | null;
            pressure?: components["schemas"]["HostPressureDto"] | null;
            stats?: components["schemas"]["HostStatsDto"] | null;
            /**
             * @description Always "ok" when the daemon is able to answer.
             * @example ok
             */
            status: string;
            /**
             * Format: int64
             * @description Seconds since the daemon started.
             */
            uptime_secs: number;
        };
        /**
         * @description Payload of the `heartbeat` control event.
         *
         *     Sent when a connection opens and on every idle interval afterwards, so a
         *     client can tell a live daemon from a dead one without polling, and tell a
         *     restarted daemon from the one it was talking to: `started_at` changes when
         *     the daemon does.
         */
        HeartbeatDto: {
            /**
             * @description On a link stream (daemon-link), an idle heartbeat after the `link` frame
             *     carries the newest position that the host sent or left out for this
             *     stream. Absent on every other heartbeat.
             */
            cursor?: string | null;
            /** @description When this daemon started, RFC 3339 in UTC. */
            started_at: string;
            /** @description The daemon's version, as `GET /v1/version` reports it. */
            version: string;
        };
        /**
         * @description A host's optional colour override.
         * @enum {string}
         */
        HostColor: "red" | "orange" | "amber" | "green" | "teal" | "blue" | "violet" | "pink";
        /** @description One host a client can address: this daemon, or one the database stores. */
        HostDto: {
            color?: components["schemas"]["HostColor"] | null;
            /**
             * @description The address a client on this machine uses. For an `ssh` host it is
             *     null until a forward is up.
             */
            endpoint?: string | null;
            /** @description Why the host is down, when it is. */
            error?: string | null;
            /**
             * @description True while `pressure.level` is `hold`: the host starts no new task
             *     and no next column.
             */
            held?: boolean;
            /**
             * @description The metrics that hold the host, with their values, for example
             *     "memory 92 %". Null while the host is not held.
             */
            held_reason?: string | null;
            icon?: string | null;
            kind: components["schemas"]["HostKind"];
            name: string;
            pressure?: components["schemas"]["HostPressureDto"] | null;
            /** @description The far daemon's address, for an `ssh` host with one configured. */
            remote?: string | null;
            stats?: components["schemas"]["HostStatsDto"] | null;
            status: components["schemas"]["HostStatus"];
            /** @description How far the host has taken this daemon's catalogs and settings. */
            sync: components["schemas"]["HostSyncDto"];
        };
        /**
         * @description How a host is reached.
         * @enum {string}
         */
        HostKind: "local" | "direct" | "ssh";
        /**
         * @description The warn and hold levels of one metric. A level that is null, or not
         *     given, is not checked.
         */
        HostLimitDto: {
            /**
             * Format: double
             * @default null
             */
            hold: number | null;
            /**
             * Format: double
             * @default null
             */
            warn: number | null;
        };
        /**
         * @description The one global set of host limits (hosts), in the `host_limits` section of
         *     the settings file. A metric that is not given keeps its default levels.
         */
        HostLimitsDto: {
            /**
             * @description CPU use in %, at or over. Warn 80, hold 90.
             * @default {
             *       "warn": 80,
             *       "hold": 90
             *     }
             */
            cpu_percent: components["schemas"]["HostLimitDto"];
            /**
             * @description Free disk in GB, under. Warn 20, hold 5.
             * @default {
             *       "warn": 20,
             *       "hold": 5
             *     }
             */
            disk_free_gb: components["schemas"]["HostLimitDto"];
            /**
             * @description The 1-minute load per logical core, at or over. No level by default:
             *     the load also counts threads that wait on the disk, so it can be high
             *     while the CPU is idle.
             * @default {
             *       "warn": null,
             *       "hold": null
             *     }
             */
            load_per_core: components["schemas"]["HostLimitDto"];
            /**
             * @description Memory used in %, at or over. Warn 85, hold 95.
             * @default {
             *       "warn": 85,
             *       "hold": 95
             *     }
             */
            memory_percent: components["schemas"]["HostLimitDto"];
            /**
             * @description Swap used in GB, over. Warn 1, no hold.
             * @default {
             *       "warn": 1,
             *       "hold": null
             *     }
             */
            swap_used_gb: components["schemas"]["HostLimitDto"];
        };
        /** @description The level of each metric of a host's stats, and the worst of them (hosts). */
        HostPressureDto: {
            cpu: components["schemas"]["PressureLevel"];
            disk: components["schemas"]["PressureLevel"];
            /** @description The worst level of the five metrics. */
            level: components["schemas"]["PressureLevel"];
            load: components["schemas"]["PressureLevel"];
            memory: components["schemas"]["PressureLevel"];
            swap: components["schemas"]["PressureLevel"];
        };
        /** @description One saved setup or update. Credential references and values never appear. */
        HostSetupDto: {
            name: string;
            operation: components["schemas"]["SetupOperation"];
            ssh: string;
            state: components["schemas"]["SetupState"];
            steps: components["schemas"]["SetupStep"][];
            tools?: components["schemas"]["SetupTools"] | null;
        };
        /** @description One sample of a host's machine (hosts). */
        HostStatsDto: {
            /**
             * Format: int32
             * @description The logical cores of the machine.
             */
            cores: number;
            /**
             * Format: double
             * @description The CPU use of all cores since the sample before, from 0 to 100.
             */
            cpu_percent: number;
            /**
             * Format: int64
             * @description The free space of the volume that holds the Ariadne home, for an
             *     unprivileged user.
             */
            disk_free_bytes: number;
            /** Format: int64 */
            disk_total_bytes: number;
            /**
             * Format: double
             * @description The 1-minute load average divided by `cores`.
             */
            load_per_core: number;
            /** Format: int64 */
            memory_available_bytes: number;
            /** Format: int64 */
            memory_total_bytes: number;
            /**
             * Format: double
             * @description The memory in use, from the available memory: `100 × (total −
             *     available) / total`.
             */
            memory_used_percent: number;
            /** @description When the sample was taken, as RFC 3339. */
            sampled_at: string;
            /** Format: int64 */
            swap_used_bytes: number;
        };
        /**
         * @description Whether a client can use a host's endpoint now.
         * @enum {string}
         */
        HostStatus: "ready" | "connecting" | "down";
        /** @description The sync of one host (hosts). */
        HostSyncDto: {
            /** @description Why the last push failed, when it did. */
            error?: string | null;
            /**
             * @description When the sync last changed to `in_sync`, as RFC 3339. Null where it
             *     never did.
             */
            last_in_sync_at?: string | null;
            /**
             * @description The local repositories that have no checkout of the same forge
             *     repository on the host. Nothing is registered for them.
             */
            missing_repositories: components["schemas"]["MissingRepositoryDto"][];
            /**
             * @description When the failed pushes are next tried, as RFC 3339. Null while the
             *     state is not `failed`.
             */
            next_retry_at?: string | null;
            /**
             * @description Each push that failed and is not repaired yet, and each skill warning
             *     of a host that is `in_sync`.
             */
            problems?: components["schemas"]["SyncProblemDto"][];
            skipped_agents?: components["schemas"]["SkippedAgentDto"][];
            /**
             * Format: int32
             * @description How many local learned permissions are not pushed, because the host
             *     has no checkout of their repository.
             */
            skipped_permissions: number;
            state: components["schemas"]["SyncState"];
        };
        /**
         * @description The `form` of an entry that is no step.
         * @enum {string}
         */
        IncludeForm: "include";
        /** @description An image or a file that goes with console input. */
        InputAttachment: {
            /** @description The bytes in base64, at most 1 MiB of it. */
            data: string;
            /** @description An `image/*` type. */
            mime_type: string;
            /** @enum {string} */
            type: "image";
        } | {
            /** @description Relative to the working directory of the session, and inside it. */
            path: string;
            /** @enum {string} */
            type: "file";
        };
        /**
         * @description When console input reaches an agent whose turn runs. Between turns both
         *     values send the text the same way.
         * @enum {string}
         */
        InputDelivery: "queue" | "now";
        /** @description Read-only inspection needs only an account with noninteractive SSH access. */
        InspectRequest: {
            ssh: string;
        };
        /**
         * @description One agent that setup can prepare the inspected machine for (agent-install).
         *     Setup installs what the agent needs there, and the sync installs the agent.
         */
        InspectedAgent: {
            /** @description Who installs what the agent needs on the inspected machine. */
            group: components["schemas"]["SetupGroup"];
            id: string;
            manual?: components["schemas"]["ManualAction"] | null;
            /** @description The display name. */
            name: string;
            /** @description Whether this daemon can run the agent on its own machine now. */
            on_this_machine: boolean;
            /** @description The `id` of the `sign_ins` entry the agent uses, or null. */
            sign_in?: string | null;
        };
        InspectedBinaries: {
            commit?: string | null;
            method: components["schemas"]["BinaryMethod"];
            tag?: string | null;
            uncommitted: boolean;
            version: string;
        };
        /** @description GitHub CLI on the inspected machine. */
        InspectedGithub: {
            group: components["schemas"]["SetupGroup"];
            manual?: components["schemas"]["ManualAction"] | null;
        };
        InspectionDto: {
            /** @description The installed agents of this daemon, then its custom entries. */
            agents: components["schemas"]["InspectedAgent"][];
            binaries: components["schemas"]["InspectedBinaries"];
            checks: components["schemas"]["SetupCheck"][];
            /** @description Who installs GitHub CLI on the inspected machine. */
            github: components["schemas"]["InspectedGithub"];
            /** @description Each sign-in that a setup request can name in `credentials`. */
            sign_ins: components["schemas"]["SignIn"][];
            /** @description The installed agents that have a kind for the inspected machine. */
            supported_agents: string[];
            supported_credentials: string[];
            target: string;
            /**
             * @description What the inspected machine lacks that no selection needs: a setup can
             *     go on without it.
             */
            warnings: string[];
        };
        /** @description Why a stored document does not parse. */
        InvalidWorkflowDto: {
            /** @description One-based line of the document. */
            line: number;
            message: string;
        };
        IssueDto: {
            assignees: string[];
            body: string;
            labels: string[];
            /** Format: int64 */
            number: number;
            title: string;
            updated_at: string;
            url: string;
        };
        /** @description Payload of `issues_changed`: the repository whose open issues moved. */
        IssuesChangedDto: {
            repository_id: string;
        };
        /**
         * @description Where the finished work of a task goes in its repository
         *     (repositories-branches-and-worktrees).
         * @enum {string}
         */
        Landing: "merge" | "pr";
        /**
         * @description One user choice or denial of an ACP permission request, keyed by the
         *     repository, the tool name, the level and the normalized input.
         */
        LearnedPermissionDto: {
            created_at: string;
            /**
             * @description The command family of a `Bash` request, such as `git rebase`, else
             *     the tool name.
             * @example git rebase
             */
            family: string;
            id: string;
            /**
             * @description The kept fields of `rawInput` as compact JSON with sorted keys, its
             *     one-time values replaced by placeholders such as `<HASH>`.
             * @example {"command":"git rebase main"}
             */
            key: string;
            level: components["schemas"]["LearnedPermissionLevel"];
            /** @description The ACP `options`. */
            options: unknown;
            /** @description The model decision, when the model was called; null otherwise. */
            output: unknown;
            repository_id: string;
            /**
             * @description The derived risk tags of the request. The row answers only a request
             *     whose tags are all among them.
             */
            risk_tags: string[];
            scope: components["schemas"]["LearnedPermissionScope"];
            /** @description The option id of the final choice. */
            selected_option: string;
            /** @description The repository permission mode at the time of the decision. */
            target: components["schemas"]["LearnedPermissionTarget"];
            /** @description The ACP `toolCall`, its `rawInput` with sorted keys. */
            tool_call: unknown;
            /**
             * @description `toolCall.name`, else `toolCall._meta.claudeCode.toolName`, else `toolCall.title`.
             * @example Bash
             */
            tool_name: string;
            updated_at: string;
        };
        /**
         * @description How much of a request a learned permission answers for.
         * @enum {string}
         */
        LearnedPermissionLevel: "once" | "command" | "family";
        /**
         * @description Where a learned permission answers.
         * @enum {string}
         */
        LearnedPermissionScope: "repository" | "all";
        /**
         * @description The repository permission mode a learned permission was decided under.
         * @enum {string}
         */
        LearnedPermissionTarget: "auto" | "ask" | "learn" | "ai";
        LearnedPermissionsResponse: {
            items: components["schemas"]["LearnedPermissionDto"][];
        };
        /**
         * @description Payload of the `link` control event of a link stream (daemon-link, "Link
         *     frame of a resume").
         *
         *     Sent once, after the opening `heartbeat` and after the replay, if any.
         */
        LinkDto: {
            /** @description The position of the newest ring entry when the host followed the ring. */
            cursor: string;
            /** @description True where the host sent each frame after `after` again. */
            resumed: boolean;
        };
        /** @description The origin of a goal that receives tasks from another daemon. */
        LinkedGoalDto: {
            origin_goal_id: string;
        };
        LocationDto: {
            /** Format: int64 */
            line?: number | null;
            path: string;
        };
        /** @description One captured daemon log line. */
        LogLineDto: {
            /**
             * @description Log level as tracing prints it.
             * @example INFO
             */
            level: string;
            /** @description Message followed by the event's fields as ` key=value` pairs. */
            message: string;
            /**
             * @description The emitting resource's `service.name` (`ariadned`, `ariadne-desktop`,
             *     `ariadne-cli`).
             * @example ariadned
             */
            service: string;
            /**
             * @description Module path the event was emitted from.
             * @example ariadne_daemon::scheduler
             */
            target: string;
            /**
             * @description When the event was recorded, RFC 3339.
             * @example 2026-08-18T12:34:56.789012Z
             */
            ts: string;
        };
        /** @description Response of `GET /v1/logs`: the telemetry store's tail, oldest first. */
        LogSnapshotResponse: {
            lines: components["schemas"]["LogLineDto"][];
        };
        LoginMethodDto: {
            /** @description The command for the user to run on the session's host. */
            command: string | null;
            description: string | null;
            id: string;
            kind: components["schemas"]["LoginMethodKind"];
            name: string;
        };
        /** @enum {string} */
        LoginMethodKind: "agent" | "terminal";
        /** @description The worker's explicit maintenance hold and drain state. */
        MaintenanceDto: {
            active: boolean;
            ready: boolean;
        };
        MaintenanceRequest: {
            active: boolean;
        };
        /** @description Work the user does by hand on the new machine. It never holds a credential value. */
        ManualAction: {
            /** @description The exact command to run on the new machine, or null where no command exists. */
            command?: string | null;
            /** @description Why Ariadne cannot do this, and what to do, in plain words. */
            reason: string;
        };
        /**
         * @description The state of one member of the parallel step that a task is on (workflows,
         *     "Entry into a parallel step").
         * @enum {string}
         */
        MemberStatus: "running" | "completed" | "failed";
        /** @description Text the agent wrote, or a message the user sent into the running turn. */
        MessageStepDto: {
            content: components["schemas"]["ContentBlockDto"][];
            created_at: string;
            id: string;
            lane: string;
            /** @description The ACP `messageId`, where the agent sent one. */
            message_id?: string | null;
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            /**
             * @description `console` for a message the user sent into the running turn
             *     (acp-runtime, "Store of a steered message"). None for the agent's own
             *     text.
             */
            source?: string | null;
            /** @description Still taking text: `text_append` ops extend it. */
            streaming: boolean;
            turn_id: string;
        };
        /** @description A local repository a host has no checkout of. */
        MissingRepositoryDto: {
            /** @description `owner/repo` on its forge; null for a repository with no forge. */
            forge?: string | null;
            /** @description The local repository's id. */
            id: string;
        };
        ModeDto: {
            description?: string | null;
            id: string;
            name: string;
        };
        /** @description The session's mode and the modes the agent offers. */
        ModeStateDto: {
            available: components["schemas"]["ModeDto"][];
            current_id?: string | null;
        };
        /**
         * @description One thing an agent can be pinned to, as served by `GET /v1/models`: a
         *     registry agent on a model discovery found it offering
         *     (`claude-acp:claude-opus-5`). Every entry names both halves — there
         *     is no bare-agent entry, because a model is required wherever an agent is
         *     pinned.
         *
         *     The id is what a request writes as its `model`, whole. `agent_id` is its
         *     registry prefix. Discovery supplies the description and efforts.
         *     The user sets the enabled flag and optional rank independently.
         */
        ModelDto: {
            /** @description Stable registry agent id. */
            agent_id: string;
            /** @description One line about the model, which is what a picker shows beside the id. */
            description?: string | null;
            /**
             * @description The reasoning efforts this entry can be run at, cheapest first; empty
             *     where the model takes none, or where nothing knows what it takes.
             */
            efforts: components["schemas"]["EffortDto"][];
            /**
             * @description Whether an agent can be staffed on this entry. Every model is enabled
             *     until the user turns it off; a disabled one stays in the catalog,
             *     where it is shown as off and refused as a pin.
             */
            enabled: boolean;
            /**
             * @description The AI gateway that serves the model (ai-gateways). Absent on every
             *     other row.
             */
            gateway?: string | null;
            /** @example claude-acp:claude-opus-5 */
            id: string;
            rank?: components["schemas"]["ModelRank"] | null;
        };
        /** @description The price of one model, in USD for each million tokens. */
        ModelPriceDto: {
            /**
             * Format: double
             * @description Prompt tokens that the cache served.
             */
            cache_read: number;
            /**
             * Format: double
             * @description Prompt tokens written to the cache.
             */
            cache_write: number;
            /**
             * Format: double
             * @description Prompt tokens that no cache served.
             */
            input: number;
            model: string;
            /** Format: double */
            output: number;
            /** @description The provider on models.dev: `anthropic`, `openai` or `google`. */
            provider: string;
            source: components["schemas"]["PriceSource"];
        };
        /**
         * @description A user-set rank, independent of discovery and model availability.
         *
         *     `fast`, `balanced`, `frontier` and `flagship` are a ladder of capability
         *     and cost, from `fast` up. `local` is off the ladder: it says where a model
         *     runs.
         * @enum {string}
         */
        ModelRank: "flagship" | "frontier" | "balanced" | "fast" | "local";
        /**
         * @description The ranking of the unranked models by the default decision model: how far
         *     it is, or how the last one ended.
         */
        ModelRankingDto: {
            /**
             * @description The ids of the models that got no rank: the decision model failed, did
             *     not answer in time or gave an invalid answer.
             */
            failed: string[];
            /** @description How many of them have a rank now. */
            ranked: number;
            /** @description Whether questions are still open. */
            running: boolean;
            /** @description How many models had no rank when it started. */
            total: number;
        };
        /** @description Body of `POST /v1/sessions/{id}/console/queue/{message_id}/move`. */
        MoveQueuedMessageRequest: {
            /**
             * @description Where the message goes among the queued messages, from 0. A position
             *     past the end is the last one.
             */
            position: number;
        };
        /**
         * @description Body of `POST /v1/tasks/{id}/move`: the host a task with no running agent
         *     moves to (hosts).
         */
        MoveTaskRequest: {
            /**
             * @description `local` for this daemon, else a `ready` host of `GET /v1/hosts`.
             *     Omitted = the daemon places the task on the best eligible host other
             *     than the one it is on.
             * @example worker
             */
            host?: string | null;
        };
        /** @enum {string} */
        NoteSeverity: "info" | "warning";
        /** @description A line the daemon says about the session. */
        NoteStepDto: {
            created_at: string;
            id: string;
            lane: string;
            /** @description The kind of the event the note is about. */
            origin: string;
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            severity: components["schemas"]["NoteSeverity"];
            text: string;
            turn_id: string;
        };
        /**
         * @description The agent of a landing step asking the daemon to open the pull or merge
         *     request its task lands by. The daemon runs the forge's own CLI, so this
         *     carries only what the agent cannot read off the task or the repository
         *     itself.
         */
        OpenPullRequestRequest: {
            /** @description Filled from the repository's own request template. */
            body: string;
            /** @description Titled by the repository's own commit conventions. */
            title: string;
        };
        ParseWorkflowRequest: {
            document: string;
        };
        /**
         * @description Response of `POST /v1/workflows/parse`: what a document says, read without
         *     saving it anywhere.
         */
        ParsedWorkflowDto: {
            description?: string | null;
            name: string;
            steps: components["schemas"]["WorkflowEntryDto"][];
        };
        PatchHost: {
            color?: components["schemas"]["HostColor"] | null;
            endpoint?: string;
            icon?: string | null;
            remote?: string | null;
        };
        /** @description A file or directory the daemon depends on. */
        PathStateDto: {
            exists: boolean;
            path: string;
            /**
             * @description Whether the daemon may write it, asked of the kernel (`access(2)`)
             *     rather than inferred from the permission bits, which say nothing
             *     about the user the daemon happens to run as. For a path that does not
             *     exist yet this is its directory's answer: whether it could be created.
             *     Nothing is written to find out.
             */
            writable: boolean;
        };
        PermissionAnswerDto: {
            /** @description `console`, `ai`, `learned` or `auto`. */
            decided_by?: string | null;
            /** @description The name of the option chosen, or `cancelled`. */
            label: string;
            option_id?: string | null;
        };
        /**
         * @description How the ACP runtime answers a tool permission request.
         * @enum {string}
         */
        PermissionMode: "auto" | "ask" | "learn" | "ai";
        PermissionOptionDto: {
            id: string;
            /** @description `allow_once`, `allow_always`, `reject_once` or `reject_always`. */
            kind?: string | null;
            name: string;
        };
        /** @description The fields in a `permission.replied` event payload. */
        PermissionReplyDto: {
            ai_error?: string | null;
            /** Format: double */
            allow_threshold?: number | null;
            cap?: string | null;
            console_option_id?: string | null;
            /** Format: double */
            danger?: number | null;
            decided_by: string;
            /** Format: double */
            deny_threshold?: number | null;
            label?: string | null;
            /** @description The row that answered without a console choice. */
            learned_id: string | null;
            /** @description The normalized command key or family of the answering row. */
            learned_key: string | null;
            /** @description `command` or `family` when a row answered. */
            learned_level: string | null;
            operation?: string | null;
            option_id?: string | null;
            probabilities?: unknown;
            risk_tags?: string[] | null;
            session_id: unknown;
        };
        /** @enum {string} */
        PermissionState: "pending" | "answered" | "cancelled";
        /** @description A permission the agent asked for a tool call. */
        PermissionStepDto: {
            /** @description Why the AI permission model had a part, where it did. */
            ai?: string | null;
            answer?: components["schemas"]["PermissionAnswerDto"] | null;
            created_at: string;
            id: string;
            lane: string;
            /** @description The learned rule that answered, as `command` or `family <key>`. */
            learned?: string | null;
            options: components["schemas"]["PermissionOptionDto"][];
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            question: string;
            state: components["schemas"]["PermissionState"];
            subagent?: components["schemas"]["SubagentRefDto"] | null;
            tool: components["schemas"]["PermissionToolDto"];
            tool_call_id: string;
            turn_id: string;
        };
        PermissionToolDto: {
            kind?: string | null;
            subject?: string | null;
            title: string;
        };
        /** @description The daemon's selected session location and the reason for its selection. */
        PlaceDto: {
            available: boolean;
            name: string;
            reason: string;
        };
        /** @description What an approval of a plan document did. */
        PlanApprovalDto: {
            /** @description The status of the goal now. */
            status: components["schemas"]["GoalStatus"];
            /** @description The tasks that the approval created, in the order of the document. */
            tasks: components["schemas"]["ApprovedPlanTask"][];
        };
        /**
         * @description Who saved a revision of a plan document.
         * @enum {string}
         */
        PlanDocumentAuthor: "user" | "orchestrator";
        /** @description One revision of the plan document of a goal. */
        PlanDocumentDto: {
            /**
             * Format: int64
             * @description The revision that the user approved, or null before the approval. The
             *     document takes no save after it.
             */
            approved_revision?: number | null;
            author?: components["schemas"]["PlanDocumentAuthor"] | null;
            goal_id: string;
            /**
             * Format: int64
             * @description The highest revision before this one saved by the other author, or null
             *     where the other author saved none before it.
             */
            other_author_revision?: number | null;
            /** @description What the check of the save found, in the order of the lines. */
            problems: components["schemas"]["PlanProblem"][];
            review?: components["schemas"]["PlanReviewDto"] | null;
            /**
             * Format: int64
             * @description Counts from 1. It is 0, with an empty text and no author, before the
             *     first save.
             */
            revision: number;
            /** @description The whole document, in Markdown. */
            text: string;
        };
        /** @description A plan of the agent or of a subagent. */
        PlanDto: {
            entries: components["schemas"]["PlanEntryDto"][];
            markdown?: string | null;
            /** @description The file the plan is written in, for a `markdown` plan. */
            path?: string | null;
            /** @description The id of the stored event that opened the plan. */
            plan_id: string;
            removed: boolean;
            /** @description The turn that last changed the plan. */
            turn_id?: string | null;
            updated_at: string;
            variant: components["schemas"]["PlanVariant"];
        };
        PlanEntryDto: {
            content: string;
            priority?: string | null;
            status: string;
        };
        /** @description One thing that a setup request causes, and who does it. */
        PlanItem: {
            /** @description What happens, in plain words. */
            detail: string;
            group: components["schemas"]["SetupGroup"];
            /** @description The name of the progress step that does the item. */
            id: string;
            manual?: components["schemas"]["ManualAction"] | null;
            title: string;
        };
        /** @description One thing that is wrong in a plan document, and where. */
        PlanProblem: {
            /** @description One-based line number. */
            line: number;
            message: string;
        };
        /**
         * @description A review of the plan document that the orchestrator runs now
         *     (plan-documents).
         */
        PlanReviewDto: {
            /**
             * Format: int64
             * @description The revision that the user sent back for review.
             */
            revision: number;
            /** @description The orchestrator session running the review. */
            session_id: string;
        };
        /** @enum {string} */
        PlanVariant: "entries" | "markdown";
        /** @description An agent command, keyed by its stable registry identifier. */
        PortableAgentDto: {
            command: string[];
            /** @description Optional icon URL configured on the agent. */
            icon?: string | null;
            id: string;
        };
        /** @description Settings shared between machines. Worker locations never enter this payload. */
        PortableConfigDto: {
            acp_agents: components["schemas"]["PortableAgentDto"][];
            acp_registry_url: string;
            /** @description Only explicitly configured flags participate in synchronization. */
            agent_flags: {
                [key: string]: string[];
            };
            /**
             * @description Whether a failed session gets an advisory diagnosis
             *     (advisory-failure-diagnosis).
             */
            ai_failure_diagnosis?: boolean;
            auto_switch: boolean;
            delete_merged_branches: boolean;
            delete_merged_worktrees: boolean;
            exhausted_patterns: string[];
            /**
             * Format: int32
             * @description The most agents at work on one host for tasks and requests. 0 is no
             *     limit. Left out, each host uses half of its logical cores, and at
             *     least 2. A worker of an older version refuses the field, so it is
             *     sent only where it is set.
             */
            host_agent_limit?: number | null;
            /** @description The host limits. Always sent; the defaults where left out. */
            host_limits?: components["schemas"]["HostLimitsDto"];
            log_filter: string;
            /** Format: int64 */
            telemetry_logs_days: number;
            /** Format: int64 */
            telemetry_rollups_days: number;
            /** Format: int64 */
            telemetry_samples_days: number;
        };
        /**
         * @description When a post arrives in the session of its recipient.
         * @enum {string}
         */
        PostArrival: "now" | "after_turn" | "unknown";
        /**
         * @description Answer of `POST /v1/tasks/{id}/posts` and of
         *     `POST /v1/remote-tasks/{id}/posts`: when the post arrives, read off its
         *     recipient at the moment the daemon queued it (posts-to-a-session, "arrives
         *     of a receipt").
         */
        PostReceiptDto: {
            arrives: components["schemas"]["PostArrival"];
            /**
             * @description One sentence for the sender: when the post arrives, and that a
             *     second post of the same body is of no use.
             */
            note: string;
            waits_on?: components["schemas"]["PostWait"] | null;
        };
        /**
         * @description Body of `POST /v1/tasks/{id}/posts`: text for the live session of another
         *     agent, with no stored row. The sender is the session header's.
         */
        PostToSessionRequest: {
            body: string;
            /** @description `orchestrator`, or the column of a staffed agent of the task. */
            to: string;
        };
        /**
         * @description What holds the turn of a recipient open, so that a post waits behind it.
         * @enum {string}
         */
        PostWait: "question" | "permission";
        /**
         * @description The work Ariadne does on one pull request as a goal of its own: one active
         *     goal per request and operation, staffed by one task whose single column
         *     Ariadne fixes for that operation, on no workflow of the catalog
         *     (reviewing-a-request, workflows).
         * @enum {string}
         */
        PrOperation: "review" | "babysit";
        /**
         * @description The level of one metric against its limits.
         * @enum {string}
         */
        PressureLevel: "ok" | "warn" | "hold";
        /**
         * @description Where the row of a price comes from.
         * @enum {string}
         */
        PriceSource: "snapshot" | "fetch";
        /** @description Response of `GET /v1/prices`. */
        PriceTableDto: {
            /**
             * @description When models.dev was last fetched with success. Null where it never
             *     was.
             */
            fetched_at?: string | null;
            /** @description One row for each model, sorted by provider and then by model. */
            prices: components["schemas"]["ModelPriceDto"][];
        };
        /**
         * @description What an agent takes in a prompt beside text and links. Both are false
         *     until its launch reports them.
         */
        PromptCapabilitiesDto: {
            /** @description The content of a file, rather than a link to it. */
            embedded_context: boolean;
            image: boolean;
        };
        PromptDto: {
            /**
             * @description The seat brief of this prompt: the one `content` carries ahead of
             *     `text`, or the one that went as the system prompt, on the first prompt
             *     of the session. Null for each other prompt.
             */
            brief: string | null;
            content: components["schemas"]["ContentBlockDto"][];
            id: string;
            /** @description The lifecycle kind of a daemon prompt, such as `agent_resume`. */
            prompt_kind?: string | null;
            /** @description `console` or `daemon`. */
            source?: string | null;
            /** @description The text as it was submitted, without the seat brief. */
            text?: string | null;
        };
        /**
         * @description One comment on a request, as the forge holds it now, read live
         *     (pull-requests), with the marks Ariadne keeps of it.
         */
        PullRequestCommentDto: {
            /** @description A later comment in the thread is by the integration login. */
            answered: boolean;
            author_is_bot: boolean;
            author_login: string;
            body: string;
            created_at: string;
            /** @description An Ariadne review session posted it (reviewing-a-request). */
            from_review?: boolean;
            /**
             * @description The forge's id of the comment, `rc-<n>`, `ic-<n>`, `rv-<n>` or
             *     `note-<n>`: what `reply` and `resolve` take.
             */
            id: string;
            in_reply_to?: string | null;
            /** @description `review_comment`, `issue_comment` or `review`. */
            kind: string;
            /** Format: int64 */
            line?: number | null;
            /**
             * @description A review comment the forge no longer places on a line of the change:
             *     `line` is then the one it was written on.
             */
            outdated?: boolean;
            path?: string | null;
            pull_request_id: string;
            /** @description The forge reports the thread resolved. */
            resolved: boolean;
            side?: components["schemas"]["AnchorSide"] | null;
            /**
             * @description The forge's thread or discussion; the conversation of the request
             *     is one thread.
             */
            thread_id: string;
            /** @description When the request's session was told of it. */
            told_at?: string | null;
        };
        /**
         * @description A pull request as the forge holds it now, read live (pull-requests), with
         *     what Ariadne keeps of it where Ariadne works on it: the request a task
         *     opened, one that asks for the user's review, or one of the user's they asked
         *     Ariadne to review.
         */
        PullRequestDto: {
            /** @description Explicit review result for the current commit; absent until submitted. */
            ariadne_review_result?: string | null;
            author_login: string;
            /**
             * @description Whether the user asked Ariadne to keep this request of their own by
             *     hand (babysitting-a-request-by-hand).
             */
            babysit_asked?: boolean;
            babysit_effort?: string | null;
            /** @description The pin the user picked for that keeper session. */
            babysit_model?: string | null;
            /**
             * @description The session of the babysit that runs now on this request, while the
             *     user asks Ariadne to babysit it (babysitting-a-request-by-hand); null
             *     otherwise, and null while a new babysit waits for its session.
             */
            babysit_session_id?: string | null;
            /** @description The skills that keeper session loads beside `pr-babysit`. */
            babysit_skills?: string[];
            base_branch: string;
            /** @description Whether the base branch has commits the head does not. */
            behind_base?: boolean;
            /** @description The request's description. */
            body?: string;
            /** @description The rolled-up checks: `pending`, `success`, `failure` or `none`. */
            checks: string;
            draft: boolean;
            /** @description The checks that failed on the head, read as `unanswered_comments` is. */
            failed_checks?: components["schemas"]["FailedCheckDto"][];
            head_branch: string;
            head_repo?: string | null;
            head_sha: string;
            /**
             * @description Ariadne's id of the request while it works on it; null on a request
             *     nobody works on, which the forge alone holds.
             */
            id?: string | null;
            /**
             * @description The forge's own mergeability for the head now: `clean`, `blocked`,
             *     `dirty` or `unknown` where the forge has not finished computing it.
             */
            mergeable?: string;
            /** Format: int64 */
            number: number;
            opened_at: string;
            /**
             * @description The open tasks of Ariadne's operations on this request, one per
             *     operation (reviewing-a-request, babysitting-a-request-by-hand): what
             *     Forge reads to link the task.
             */
            operations?: components["schemas"]["PullRequestOperationRefDto"][];
            /** @description The task that opened the request: its author keeps it (workflows). */
            origin_task_id?: string | null;
            repository_id: string;
            /**
             * @description Whether the user asked Ariadne to review this request of their own
             *     (reviewing-a-request).
             */
            review_asked?: boolean;
            review_decision: string;
            review_effort?: string | null;
            /** @description The pin the user picked for that review. */
            review_model?: string | null;
            /** @description Whether the request asks for the user's review (reviewing-a-request). */
            review_requested?: boolean;
            /**
             * @description The session of the review that runs now on this request, while the
             *     user asks Ariadne to review it (reviewing-a-request); null otherwise,
             *     and null while a new review waits for its session.
             */
            review_session_id?: string | null;
            /** @description The skills that review loads beside `pr-reviewer`. */
            review_skills?: string[];
            /** @description `author` for a request of the user's, `reviewer` for any other. */
            role: string;
            /**
             * @description The newest session on this request, if any: its review or keeper
             *     session (reviewing-a-request, babysitting-a-request-by-hand), or the
             *     author of the task that opened it (workflows).
             */
            session_id?: string | null;
            /** @description `open`, `merged` or `closed`. */
            state: string;
            title: string;
            /**
             * Format: int64
             * @description The threads that wait on the user's login. Read where Ariadne works
             *     on the request, or where the request is read on its own; 0 on a row
             *     of a list nobody works on.
             */
            unanswered_comments?: number;
            /** @description When the forge last saw the request move. */
            updated_at: string;
            url: string;
        };
        /** @description An open request a search found that is not the user's own. */
        PullRequestMatchDto: {
            author_login: string;
            /** Format: int64 */
            number: number;
            title: string;
            /** @description Whether Ariadne works on it. */
            tracked: boolean;
            url: string;
        };
        /** @description The open task of an operation on a request. */
        PullRequestOperationRefDto: {
            operation: components["schemas"]["PrOperation"];
            task_id: string;
        };
        /** @description One page of `GET /v1/pull-requests`, the most recently updated first. */
        PullRequestPageDto: {
            /** @description The `cursor` that continues after this page; null on the last one. */
            next_cursor?: string | null;
            pull_requests: components["schemas"]["PullRequestDto"][];
        };
        /** @description Payload of `pull_requests_changed`: the repository whose requests moved. */
        PullRequestsChangedDto: {
            repository_id: string;
        };
        /**
         * @description What the person did with a question, as ACP names it.
         * @enum {string}
         */
        QuestionAction: "accept" | "decline" | "cancel";
        /**
         * @description One open question an agent asks with ACP `elicitation/create` in form
         *     mode, as `GET /v1/sessions/{id}/questions` lists it (acp-runtime).
         */
        QuestionDto: {
            created_at: string;
            id: string;
            /** @description The agent's own text over the form. */
            message: string;
            /** @description The `requestedSchema` of the ACP request, unchanged. */
            schema: Record<string, never>;
            /** @description The Ariadne session whose agent asks. */
            session_id: string;
        };
        QuestionOptionDto: {
            description?: string | null;
            id: string;
            label: string;
        };
        /** @enum {string} */
        QuestionState: "open" | "answered" | "declined" | "cancelled";
        /** @description A question the agent asked through an ACP form elicitation (acp-runtime). */
        QuestionStepDto: {
            /** @description The answer, once it was answered. */
            answer?: string | null;
            /** @description The accepted values, keyed by field name. */
            answers?: unknown;
            created_at: string;
            /** @description The complete requested form schema, when the host supplies it. */
            form?: unknown;
            hint: string;
            id: string;
            lane: string;
            options: components["schemas"]["QuestionOptionDto"][];
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            question: string;
            recommendation_reason?: string | null;
            recommended?: string | null;
            request_id: string;
            state: components["schemas"]["QuestionState"];
            turn_id: string;
        };
        /** @description A console message that waits for its turn. */
        QueuedMessageDto: {
            id: string;
            text: string;
        };
        /** @description A call's raw input and raw output, as the agent sent them. */
        RawToolDto: {
            input?: unknown;
            output?: unknown;
            /** @description The original tool name supplied by the agent. */
            title?: string | null;
        };
        /** @description Body of `POST /v1/remote-tasks/read`: the tasks a source reads again. */
        ReadRemoteTasksRequest: {
            /** @description 500 ids at most. */
            ids: string[];
        };
        /** @description Answer of `POST /v1/remote-tasks/read`, in the order of the ids asked. */
        ReadRemoteTasksResponse: {
            /** @description The ids that name no task on this daemon. */
            missing: string[];
            tasks: components["schemas"]["TaskDto"][];
        };
        /**
         * @description A fleet state with the time at which the host received it. The source
         *     does not send `received_at`.
         */
        ReceivedFleetStateDto: components["schemas"]["FleetStateDto"] & {
            /** @description When the host received this revision, as RFC 3339. */
            received_at: string;
        };
        /**
         * @description One learned permission to write whole, as another daemon pushes it (hosts).
         *     A row with the same repository, tool name, level and key keeps its id and
         *     `created_at`, and takes everything else from the request.
         */
        RecordLearnedPermissionRequest: {
            family: string;
            key: string;
            level: components["schemas"]["LearnedPermissionLevel"];
            options: unknown;
            output?: unknown;
            repository_id: string;
            risk_tags: string[];
            scope: components["schemas"]["LearnedPermissionScope"];
            selected_option: string;
            target: components["schemas"]["LearnedPermissionTarget"];
            tool_call: unknown;
            tool_name: string;
        };
        /**
         * @description Body of `POST /v1/remote-tasks/{id}/posts`: a post of the source
         *     orchestrator to a column of a worker-protocol task on this worker.
         */
        RemotePostRequest: {
            /** @description The body of the post, or of the dropped post when `dropped` is set. */
            body: string;
            /**
             * @description Set when this is a notice that the source dropped the post in `body`
             *     of a worker agent to its orchestrator: the reason. The worker puts a
             *     notice into the session, not a post, and asks for no answer.
             */
            dropped?: string | null;
            /** @description The persistent daemon ID of the source that sends the post. */
            source_daemon_id: string;
            /** @description The column of a staffed agent of the task. */
            to: string;
        };
        /** @description How a moved task starts on its new host. */
        RemoteTaskMove: {
            /**
             * @description The branch the task works on. It keeps it on every host, also after a
             *     rename.
             */
            branch: string;
            /**
             * @description The move, unique for each one. A revoke names it, so it reaches only
             *     the copy this move made.
             */
            id: string;
            /**
             * @description The column the task was in on its old host. It starts on this column,
             *     not on the first one. Null = the first column.
             */
            step?: string | null;
            /**
             * @description The daemon ID of the worker the source sends the draft to. Another
             *     worker behind the endpoint refuses it with `409` and makes no copy.
             */
            worker_id?: string | null;
        };
        /** @description The parent of a far subtask, a task of the source. */
        RemoteTaskParent: {
            id: string;
            /** @description The fan-out step of the parent that the subtask belongs to. */
            step: string;
            title: string;
        };
        /** @description Explicit protocol negotiation, independent of application version. */
        RemoteTaskProtocol: {
            /** @description Negotiated optional operations. New source references require source-dependency-controls-v1. */
            capabilities?: string[];
            daemon_id: string;
            protocol: string;
        };
        /** @description Body of `POST /v1/pull-requests/{id}/comments/{comment_id}/reply`. */
        ReplyCommentRequest: {
            body: string;
        };
        RepositoryDto: {
            /** @default false */
            auto_merge: boolean;
            base_branch: string;
            created_at: string;
            /**
             * @description The workflow a new goal runs on where its request names none, a name
             *     of the catalog (`GET /v1/workflows`).
             * @example develop-review-land
             */
            default_workflow: string;
            description?: string | null;
            forge?: components["schemas"]["ForgeDto"] | null;
            id: string;
            /**
             * @description Where the finished work of a task goes. A daemon of an older release
             *     sends none.
             */
            landing: components["schemas"]["Landing"];
            /** @description Absolute path of the checkout. */
            path: string;
            /**
             * @description How the ACP permission requests of every session in this checkout are
             *     answered.
             */
            permission_mode: components["schemas"]["PermissionMode"];
            /**
             * @description The tool of the specifications of this repository. A daemon of an
             *     older release sends none.
             */
            specification: components["schemas"]["SpecificationTool"];
            updated_at: string;
        };
        /**
         * @description Payload of the `resync` control event.
         *
         *     Sent as the last message of a connection that fell too far behind: the
         *     daemon dropped `missed` events for it and closes the stream. The client
         *     must refetch its REST state before following the stream again (an
         *     `EventSource` reconnects on its own).
         */
        ResyncDto: {
            /**
             * Format: int64
             * @description Events this connection lost. Informational: they cannot be recovered.
             */
            missed: number;
        };
        /** @description Retry the identified dependency failure into a newer blocked draft revision. */
        RetryRemoteDependencyRequest: {
            operation_id: string;
            /** Format: int64 */
            revision: number;
        };
        /** @description One inline comment of a review (reviewing-a-request). */
        ReviewCommentRequest: {
            /** @description What goes wrong, and how to fix it. */
            body: string;
            /**
             * Format: int64
             * @description The line in the new version of the file.
             */
            line: number;
            path: string;
            /** @description `P0`, `P1` or `P2`. */
            priority: string;
            /** @description A short title of the defect; the comment opens on `[P0] Title`. */
            title?: string;
        };
        /** @description Body of `POST /v1/goals/{id}/plan/review`. */
        ReviewPlanDocumentRequest: {
            /**
             * Format: int64
             * @description The revision to send back for review. It is the last one.
             */
            revision: number;
        };
        /**
         * @description What a revoke did to the copy.
         * @enum {string}
         */
        RevokeOutcome: "revoked" | "ended" | "finished" | "newer" | "missing" | "running" | "changed";
        /**
         * @description Body of `POST /v1/remote-tasks/{id}/revoke`: the source no longer owns
         *     the copy that move `move_id` made (hosts).
         */
        RevokeRemoteTaskRequest: {
            /**
             * @description The move that revokes the copy. The same revoke again answers
             *     `revoked`, so a source that lost the answer can ask again.
             */
            by?: string;
            /**
             * @description Cancel the copy also where it started. Without it, a copy that
             *     started or has a running agent is left as it is.
             */
            force?: boolean;
            /** @description The move that made the copy, empty for a copy that no move made. */
            move_id?: string;
            /**
             * @description The copy's `updated_at` as the source last read it. A copy that
             *     changed since, by an edit or a new status, is left as it is.
             */
            updated_at?: string | null;
            /**
             * @description The daemon ID of the worker the source revokes the copy on. Another
             *     worker behind the same endpoint refuses the revoke with `409`.
             */
            worker_id?: string | null;
        };
        /** @description Answer of `POST /v1/remote-tasks/{id}/revoke`. */
        RevokeRemoteTaskResponse: {
            outcome: components["schemas"]["RevokeOutcome"];
            /** @description The daemon ID of the worker that answered. */
            worker_id?: string;
        };
        /**
         * @description A run of steps: the tool calls, thoughts, subagents, permissions, notes,
         *     errors and compactions between two messages or questions. The leading
         *     run of a long turn also holds its older messages and questions.
         */
        RunSegmentDto: {
            /**
             * @description The `before` cursor of the steps route that pages the run. None for
             *     the last run of the turn: the route pages it with no cursor.
             */
            before?: string | null;
            /** Format: int64 */
            cancelled: number;
            /**
             * Format: int64
             * @description The tool calls of the run, by their status.
             */
            completed: number;
            /**
             * @description The time of the newest event of the run; none while the last run of
             *     a running turn goes on.
             */
            ended_at?: string | null;
            /** Format: int64 */
            failed: number;
            /** @description The id of the first step of the run. */
            id: string;
            /** Format: int64 */
            interrupted: number;
            /** Format: int64 */
            messages: number;
            /** Format: int64 */
            questions: number;
            /**
             * Format: int64
             * @description Calls that are not done: running, or pending.
             */
            running: number;
            started_at: string;
            /** Format: int64 */
            steps: number;
        };
        /** @description Body of `PUT /v1/goals/{id}/plan`. */
        SavePlanDocumentRequest: {
            /**
             * Format: int64
             * @description The revision that the edit started from, 0 for the first save. A save
             *     on a revision that is not the last one is refused.
             */
            base_revision: number;
            /** @description The whole document. It replaces the text of the last revision. */
            text: string;
        };
        SearchDetailDto: {
            query?: string | null;
            text?: string | null;
        };
        /**
         * @description Where an agent sits: the orchestrator of a goal, the agent of one workflow
         *     column of a task, the reviewer or keeper of a pull request
         *     (reviewing-a-request, babysitting-a-request-by-hand), or the explainer of a
         *     change (explanations).
         *
         *     A seat is a position, not an identity. Every agent below the orchestrator
         *     is generic, and what it can do comes from the skills it loads; the seat is
         *     only what the state machine and the launcher need to know about it.
         * @enum {string}
         */
        Seat: "orchestrator" | "agent" | "reviewer" | "keeper" | "explainer";
        /**
         * @description Body of `POST /v1/tasks/{id}/send-back`: the user sends back the step that
         *     the task waits on.
         */
        SendBackRequest: {
            /**
             * @description What the agent that gets the work back must change. A blank one is
             *     refused.
             */
            note: string;
        };
        /**
         * @description How a session takes a message that is sent now.
         * @enum {string}
         */
        SendNow: "steer" | "interrupt";
        /**
         * @description A mode or config option a user chose: pending until the agent confirms
         *     it, or refused with the reason.
         */
        SessionChoiceDto: {
            /** @description Why the agent refused the value; null while the choice is pending. */
            error?: string | null;
            id: string;
            /** @description The id of the config option; null for the mode. */
            option_id?: string | null;
            value: string;
        };
        SessionDto: {
            attention_reason?: components["schemas"]["AttentionReason"] | null;
            /** @description When the current `attention_reason` was first raised. */
            attention_since?: string | null;
            /** Format: int64 */
            context_size?: number | null;
            /**
             * Format: int64
             * @description The context window position the agent most recently reported. Both
             *     fields stay null until the agent sends a `usage_update`.
             */
            context_used?: number | null;
            created_at: string;
            /**
             * @description Effort that model was launched at, off the same pin as `model`; null =
             *     whatever the agent runs it at.
             * @example high
             */
            effort?: string | null;
            ended_at?: string | null;
            goal_id?: string | null;
            /**
             * @description The host the session runs on: `local` for this daemon, else the name
             *     of the host (`GET /v1/hosts`) that runs the far task of the session.
             * @example local
             */
            host?: string;
            /**
             * @description The durable id of the daemon that runs the session: this daemon's own
             *     id, else the id of the worker that runs the far task of the session.
             */
            host_daemon_id?: string;
            id: string;
            /** @description The ACP agent's own session id. */
            internal_session_id?: string | null;
            last_activity_at?: string | null;
            /**
             * @description Model requested at launch, `<agent>:<model>`: the registry agent the
             *     session runs on, and the model of it.
             */
            model: string;
            /**
             * @description The pull request this session watches (pull-requests); null for every
             *     other session.
             */
            pull_request_id?: string | null;
            seat?: components["schemas"]["Seat"] | null;
            status: components["schemas"]["SessionStatus"];
            /**
             * @description The workflow column `task_agent_id` works, where the session still has
             *     one; null for an orchestrator, a PR session, or an agent its task
             *     no longer staffs.
             */
            step?: string | null;
            /**
             * @description The session this one replaced on its seat, when a switch started it
             *     (`POST /v1/sessions/{id}/switch`); null otherwise.
             */
            switched_from?: string | null;
            /** @description The staffed agent this session runs; None for an orchestrator or PR session. */
            task_agent_id?: string | null;
            /** @description None for an orchestrator or a PR session. */
            task_id?: string | null;
            /**
             * @description What this session's agent has spent, summed over every transcript it
             *     reported under. Zeros while nothing has been reported.
             */
            usage: components["schemas"]["TokenUsageDto"];
            /** @description The worktree or repository working directory. */
            worktree_path?: string | null;
        };
        SessionEntryDto: {
            /** @description The registry agent this conversation runs on (`GET /v1/acp-agents`). */
            agent_id: string;
            attention_reason?: components["schemas"]["AttentionReason"] | null;
            attention_since?: string | null;
            /** Format: int64 */
            context_size?: number | null;
            /** Format: int64 */
            context_used?: number | null;
            /** @description When Ariadne created the row. */
            created_at?: string | null;
            /**
             * @description Effort that model was launched at, off the same pin as `model`.
             * @example high
             */
            effort?: string | null;
            ended_at?: string | null;
            goal_id?: string | null;
            /**
             * @description The host the session runs on: `local` for this daemon, else the name
             *     of the host (`GET /v1/hosts`) that runs the far task of the session.
             * @example local
             */
            host?: string;
            /**
             * @description The durable id of the daemon that runs the session: this daemon's own
             *     id, else the id of the worker that runs the far task of the session.
             */
            host_daemon_id?: string;
            /** @description Ariadne's session id. */
            id: string;
            /** @description The ACP agent's own session id. */
            internal_session_id?: string | null;
            /** @description When this session was last active, which the page is ordered by. */
            last_activity_at?: string | null;
            /** @description Model requested at launch, `<agent>:<model>`. */
            model?: string | null;
            /** @description The pull request this session watches; None for every other session. */
            pull_request_id?: string | null;
            seat?: components["schemas"]["Seat"] | null;
            status?: components["schemas"]["SessionStatus"] | null;
            /** @description The workflow column that agent works (`SessionDto.step`). */
            step?: string | null;
            /** @description The staffed agent this session runs; None for an orchestrator or PR session. */
            task_agent_id?: string | null;
            task_id?: string | null;
            /**
             * @description What this session is about: its task's title, the goal's title behind
             *     an orchestrator, or the PR review's title.
             */
            title?: string | null;
            usage?: components["schemas"]["TokenUsageDto"] | null;
            /** @description The worktree, or the recorded working directory. */
            working_directory?: string | null;
        };
        /** @description Login methods available to a blocked ACP session. */
        SessionLoginDto: {
            methods: components["schemas"]["LoginMethodDto"][];
        };
        /** @description One page of `GET /v1/sessions`, newest activity first. */
        SessionPageDto: {
            /** @description The `cursor` that continues after this page; null on the last one. */
            next_cursor?: string | null;
            sessions: components["schemas"]["SessionEntryDto"][];
            /** @description How many sessions the filters leave, over every page. */
            total: number;
            /**
             * @description The hosts that did not answer for their far tasks' sessions. The
             *     page holds every other row; empty when each host answered.
             */
            unreachable_hosts?: string[];
        };
        /** @description The state of the session a trajectory belongs to. */
        SessionStateDto: {
            /** @description The ACP agent id of the session, such as `claude-acp`. */
            agent: string;
            attention_reason?: components["schemas"]["AttentionReason"] | null;
            /** @description The choices of a user that the agent has not confirmed. */
            choices: components["schemas"]["SessionChoiceDto"][];
            /** @description The slash commands the agent offers now. */
            commands: components["schemas"]["CommandDto"][];
            config_options: components["schemas"]["ConfigOptionDto"][];
            context?: components["schemas"]["ContextWindowDto"] | null;
            cost?: components["schemas"]["CostDto"] | null;
            /**
             * @description The current value of the effort config option, else the stored
             *     effort.
             */
            effort: string | null;
            /**
             * @description The host that runs the task of the session: `local` for a session
             *     with no task, else the host name of the task (`GET /v1/hosts`).
             */
            host: string;
            login: components["schemas"]["SessionLoginDto"] | null;
            mode?: components["schemas"]["ModeStateDto"] | null;
            /** @description The current value of the model config option, else the stored model. */
            model: string | null;
            /** @description What console input can attach for the agent. */
            prompt_capabilities: components["schemas"]["PromptCapabilitiesDto"];
            /** @description The console messages that wait behind a turn, oldest first. */
            queued: components["schemas"]["QueuedMessageDto"][];
            /** @description The turn that runs now, if one does. */
            running_turn_id?: string | null;
            seat: components["schemas"]["Seat"] | null;
            /** @description What console input with `delivery: "now"` does to a turn that runs. */
            send_now: components["schemas"]["SendNow"];
            status: components["schemas"]["SessionStatus"];
            /** @description The workflow column the session works, where it still has one. */
            step: string | null;
            /** @description The title the agent gave the session, where it gave one. */
            title?: string | null;
            usage: components["schemas"]["TokenUsageDto"];
        };
        /**
         * @description Agent session lifecycle status.
         * @enum {string}
         */
        SessionStatus: "starting" | "running" | "idle" | "exited" | "failed";
        /** @description Body of `PUT /v1/ai-gateways/{name}/coding-models`: the whole list. */
        SetCodingModelsRequest: {
            models: string[];
            /**
             * @description Store the list without a read of the gateway. A daemon sets it on the
             *     list that it pushes to its hosts, because it checked the list itself.
             */
            synced?: boolean;
        };
        /**
         * @description Body of `PUT /v1/models/enabled`: one model of the catalog, turned on or
         *     off.
         *
         *     The id is a field rather than a path segment because a model id carries
         *     `:` and often `/` (`opencode:anthropic/claude-sonnet-4`) — which is a
         *     path of its own, not a segment of one.
         */
        SetModelEnabledRequest: {
            /** @description What it becomes. */
            enabled: boolean;
            /**
             * @description The entry, as `GET /v1/models` spells its `id`.
             * @example claude-acp:claude-opus-5
             */
            id: string;
        };
        /** @description Body of `PUT /v1/models/rank`. The id can contain colons and slashes. */
        SetModelRankRequest: {
            /** @description The entry, as `GET /v1/models` spells its `id`. */
            id: string;
            rank?: components["schemas"]["ModelRank"] | null;
        };
        /**
         * @description Change the mode or one config option of a live session. The agent's pin
         *     and the task's staffing do not change.
         */
        SetSessionConfigRequest: {
            /**
             * @description The id of the config option (`config_options` of the trajectory);
             *     omitted or null = the session's mode.
             */
            option_id?: string | null;
            /** @description One of the values the agent offers for it. */
            value: string;
        };
        /** @description Replace a provisional title with the owning agent's title. */
        SetTitleRequest: {
            title: string;
        };
        /** @description `PUT /v1/forge/tunnel`: turn the tunnel on or off. */
        SetTunnelRequest: {
            enabled: boolean;
        };
        /** @description A capability or prerequisite. Reports contain guidance, never command output. */
        SetupCheck: {
            id: string;
            missing: string;
            recheck: string;
            resolution: string;
            satisfied: boolean;
        };
        /** @description Durable setup progress. No credential values are accepted or returned. */
        SetupDto: {
            name: string;
            state: components["schemas"]["SetupState"];
            steps: components["schemas"]["SetupStep"][];
        };
        /**
         * @description Who installs one item of a setup on the new machine.
         * @enum {string}
         */
        SetupGroup: "ariadne_installs" | "already_present" | "manual" | "skipped";
        /**
         * @description Which kind of saved operation a [`HostSetupDto`] is.
         * @enum {string}
         */
        SetupOperation: "setup" | "update";
        /** @description An SSH worker installation request. SSH uses the daemon user's keys and config. */
        SetupRequest: {
            /** @description Source credential references only: `codex` and `github`. Never send credential values. */
            credentials?: string[];
            remote?: string | null;
            /** @description Selected source repository IDs and absolute destination paths on the worker. */
            repositories?: {
                [key: string]: string;
            };
            source?: components["schemas"]["BinarySource"];
            ssh: string;
            tools?: components["schemas"]["SetupTools"] | null;
        };
        /** @description Review of selected actions. Inspection and review never persist an operation. */
        SetupReviewDto: {
            actions: string[];
            inspection: components["schemas"]["InspectionDto"];
            /** @description One item for each thing that the request causes, each in one group. */
            plan: components["schemas"]["PlanItem"][];
            prerequisites: components["schemas"]["SetupCheck"][];
            preserved: string[];
        };
        /** @enum {string} */
        SetupState: "pending" | "running" | "incomplete" | "failed" | "complete";
        SetupStep: {
            complete: boolean;
            error?: string | null;
            group: components["schemas"]["SetupGroup"] | null;
            manual: components["schemas"]["ManualAction"] | null;
            name: string;
            /**
             * @description The user skipped the step after it failed. The step keeps its error
             *     and its manual action, and setup goes on past it.
             */
            skipped: boolean;
            /** @description What the step does, in plain words. */
            title: string;
        };
        /** @description Programs required on the worker. Git is always required when this section is present. */
        SetupTools: {
            agents?: string[];
            github?: boolean;
        };
        /** @description A sign-in service. It never carries a credential value. */
        SignIn: {
            /** @description The command that signs in on the new machine, or null where none exists. */
            command?: string | null;
            /** @description Whether Ariadne can copy this sign-in from this machine. */
            copy_supported: boolean;
            /** @description The reference a setup request names in `credentials`. */
            id: string;
            name: string;
        };
        SkillDto: {
            /**
             * @description Whether Ariadne ships this skill. A built-in is reset rather than
             *     deleted; a skill of the user's own is deleted rather than reset.
             */
            builtin: boolean;
            created_at: string;
            /**
             * @description The whole `SKILL.md`: YAML frontmatter naming the skill and describing
             *     it, then the body. This is the text set on the skill, or the one
             *     Ariadne ships while a built-in has none of its own.
             */
            document: string;
            /** @description Whether `document` is the shipped text rather than one somebody wrote. */
            document_is_default: boolean;
            /**
             * @description Kebab-case; how an agent loads the skill and how a task names it.
             * @example code-review
             */
            name: string;
            scope: components["schemas"]["SkillScope"] | null;
            /**
             * @description The seat this skill serves. A `task` skill staffs a task agent. Of
             *     the others, only `pr-reviewer` does, on the task of a review
             *     operation.
             */
            seat: components["schemas"]["SkillSeat"];
            /**
             * @description The one line the skill says about itself, read off the `description`
             *     of its frontmatter. It is what an agent sees before it opens the
             *     document, and what a listing shows.
             */
            summary: string;
            updated_at: string;
        };
        /** @description A regular supporting file, relative to its skill directory. */
        SkillFile: {
            bytes: number[];
            executable: boolean;
            path: string;
        };
        /**
         * @description What a skill is for (skills-and-staffed-agents, "Shipped skill catalog").
         * @enum {string}
         */
        SkillScope: "orchestrate" | "produce" | "review" | "explain" | "operate" | "specification";
        /**
         * @description Where a skill is used: by the orchestrator, to staff a task agent, or by a
         *     session the daemon starts itself.
         * @enum {string}
         */
        SkillSeat: "orchestrator" | "task" | "pull_request" | "explainer";
        /** @description An agent whose command is unavailable on the worker. */
        SkippedAgentDto: {
            command: string;
            id: string;
        };
        /** @description Durable source identity. Connection aliases and tunnel addresses are not identities. */
        SourceGoalReference: {
            daemon_id: string;
            description: string;
            goal_id: string;
            title: string;
        };
        /**
         * @description The `source_post` frame of `GET /v1/events/stream?source=…`: a post of a
         *     worker agent to the orchestrator of its source goal. The worker sends it
         *     on one open stream of that source, live, and never again.
         */
        SourcePostDto: {
            body: string;
            /** @description The column of the sender. */
            column: string;
            id: string;
            task_id: string;
        };
        /**
         * @description The table of the specification tools that Ariadne knows, one entry for each
         *     (specification-tools). The name of a tool is a value of the `specification`
         *     option of a repository, and the name of its skill.
         * @enum {string}
         */
        SpecificationTool: "openspec";
        /**
         * @description Body of `POST /v1/tasks/{id}/explanations` and of
         *     `POST /v1/pull-requests/{id}/explanations`.
         */
        StartExplanationRequest: {
            /** @description The effort to explain at. Absent, or `default`, is the agent's own. */
            effort?: string | null;
            /**
             * @description The model to explain with, `<agent>:<model>`.
             * @example claude-acp:claude-opus-4-5
             */
            model: string;
        };
        /** @description One step of a turn, tagged by `type`. */
        StepDto: (components["schemas"]["MessageStepDto"] & {
            /** @enum {string} */
            type: "message";
        }) | (components["schemas"]["ThoughtStepDto"] & {
            /** @enum {string} */
            type: "thought";
        }) | (components["schemas"]["ToolCallStepDto"] & {
            /** @enum {string} */
            type: "tool_call";
        }) | (components["schemas"]["PermissionStepDto"] & {
            /** @enum {string} */
            type: "permission";
        }) | (components["schemas"]["QuestionStepDto"] & {
            /** @enum {string} */
            type: "question";
        }) | (components["schemas"]["NoteStepDto"] & {
            /** @enum {string} */
            type: "note";
        }) | (components["schemas"]["ErrorStepDto"] & {
            /** @enum {string} */
            type: "error";
        }) | (components["schemas"]["SubagentStepDto"] & {
            /** @enum {string} */
            type: "subagent";
        }) | (components["schemas"]["CompactionStepDto"] & {
            /** @enum {string} */
            type: "compaction";
        });
        /**
         * @description How a step runs: one agent works an agent step, and a parallel step has one
         *     agent for each of its members.
         * @enum {string}
         */
        StepForm: "agent" | "parallel";
        /**
         * @description What a step waits for before the next one may start: the author's commit,
         *     a push, a merge onto the base, a request merged by a human, the landing
         *     that the repository asks for, or the approval of the user.
         * @enum {string}
         */
        StepGate: "committed" | "pushed" | "merged" | "request_merged" | "landed" | "approved";
        SubagentRefDto: {
            id: string;
            title: string;
        };
        /** @description A subagent the agent started, in the turn of its parent. */
        SubagentStepDto: {
            activity: components["schemas"]["ActivityDto"];
            can_cancel: boolean;
            created_at: string;
            ended_at?: string | null;
            id: string;
            lane: string;
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            started_at: string;
            /** @description `running`, `completed`, `failed` or `cancelled`, where the agent says. */
            state?: string | null;
            subagent_id: string;
            task?: string | null;
            title: string;
            turn_id: string;
        };
        /** @description Body of `PUT /v1/explanations/{id}`. */
        SubmitExplanationRequest: {
            /** @description The steps of the walkthrough, in reading order. */
            steps: components["schemas"]["ExplanationStepDto"][];
        };
        /**
         * @description Body of `POST /v1/pull-requests/{id}/reviews` (reviewing-a-request): one
         *     review, posted in the name of the integration login.
         */
        SubmitReviewRequest: {
            /** @description The body of this review round, published above its inline findings. */
            body?: string;
            comments?: components["schemas"]["ReviewCommentRequest"][];
            /** @description `request_changes` or `comment`. Every other event is refused. */
            event: string;
            /** @description Explicit completion: no_changes_required, findings, or incomplete. */
            result?: string | null;
            /** @description The commit the explicit result describes. */
            reviewed_sha?: string | null;
        };
        /** @description The subtasks of one fan-out step of a task, counted. */
        SubtaskCountDto: {
            /**
             * Format: int64
             * @description The number of the subtasks of the step.
             */
            all: number;
            /**
             * Format: int64
             * @description Those that are `finished` or `cancelled`.
             */
            done: number;
            /**
             * Format: int64
             * @description Those that are `failed`.
             */
            failed: number;
            /**
             * @description The id of the fan-out step.
             * @example plan
             */
            step: string;
        };
        /**
         * @description Switch a session to another model or agent: the old session ends, and a
         *     new one starts on the same seat, on this pin, in a new conversation.
         */
        SwitchSessionRequest: {
            /** @description The effort to run that model at; omitted = the agent's own. */
            effort?: string | null;
            /**
             * @description The model to run, `<agent>:<model>`: a registry agent (`GET
             *     /v1/acp-agents`) and a model of it (`GET /v1/models`).
             * @example claude-acp:sonnet
             */
            model: string;
        };
        /**
         * @description What a daemon holds of each setting a source syncs to it: a digest for
         *     each item key, and one for the whole (daemon-link, "Digest route", "Digest
         *     of all items").
         */
        SyncDigestDto: {
            /** @description The lowercase hex SHA-256 of the keys and digests in key order. */
            digest: string;
            /**
             * Format: int32
             * @description The format of the digests. A source that does not know it pushes
             *     everything.
             */
            format: number;
            /** @description The digest of each item, by key. */
            items: {
                [key: string]: string;
            };
        };
        /** @description One model of a [`SyncModelsRequest`]. A field that is absent stays as it is. */
        SyncModelEntry: {
            /** @description Whether the model is on. Absent = unchanged. */
            enabled?: boolean | null;
            id: string;
            rank?: components["schemas"]["ModelRank"] | null;
        };
        /**
         * @description Body of `PUT /v1/models/sync`: the ranks and disabled flags another daemon
         *     pushes (hosts). Unlike the two routes above, it takes an id that this
         *     daemon's catalog does not carry: the entry waits for the model to appear.
         */
        SyncModelsRequest: {
            models: components["schemas"]["SyncModelEntry"][];
        };
        /** @description One problem of the sync of a host (hosts). */
        SyncProblemDto: {
            /** @description When the problem last occurred, as RFC 3339. */
            at: string;
            /**
             * Format: int32
             * @description How many pushes of the item failed in a row. A warning has 0.
             */
            attempts: number;
            /**
             * @description What the push is about, for example `skill coding` or
             *     `repository owner/name`.
             */
            item: string;
            kind: components["schemas"]["SyncProblemKind"];
            /** @description What went wrong, with no item prefix. */
            message: string;
        };
        /**
         * @description What a sync problem is.
         * @enum {string}
         */
        SyncProblemKind: "failure" | "warning";
        /**
         * @description Whether a host holds what this daemon last pushed to it.
         * @enum {string}
         */
        SyncState: "in_sync" | "pending" | "failed" | "pending_restart";
        /**
         * @description One agent staffed on a task: the column it works, what it knows, and what
         *     it runs on.
         *
         *     The agent has no identity of its own. `step` says only which column of
         *     the workflow it works; the skills are what it can do. What it runs on was
         *     sized by the orchestrator when it staffed the task, or chosen by the user
         *     since — either way it is what this agent runs on, and nothing behind it
         *     changes that.
         */
        TaskAgentDto: {
            /**
             * @description What the orchestrator told this agent beyond the task itself. None =
             *     the task is the whole of it.
             */
            brief?: string | null;
            /**
             * @description The reasoning effort that model is run at. None = whatever the agent
             *     runs it at on its own.
             * @example high
             */
            effort?: string | null;
            id: string;
            /**
             * @description What this agent runs on, `<agent>:<model>`.
             * @example codex-acp:o3
             */
            model: string;
            /**
             * @description This agent's live session, the id `POST /v1/sessions/{id}/switch`
             *     takes. None while it carries no live session.
             */
            session_id?: string | null;
            /**
             * @description The skills this agent loads, in the order they reach it.
             * @example [
             *       "coding",
             *       "documentation"
             *     ]
             */
            skills: string[];
            /**
             * @description The id of the workflow column this agent works; empty for the agent
             *     of a task with no workflow.
             */
            step: string;
        };
        /**
         * @description Payload of `task_branch_updated`: where a task's branch points now.
         *
         *     A commit in the task's worktree changes nothing in the store, so no
         *     other event says the task's diff is no longer the one a client fetched.
         */
        TaskBranchDto: {
            /** @description The task branch whose head moved. */
            branch: string;
            goal_id?: string | null;
            /** @description Full sha of the commit the branch points at now. */
            head: string;
            task_id: string;
        };
        /**
         * @description Payload of `task_deleted`: the id of the gone task, and its parent where
         *     it was a subtask.
         */
        TaskDeletedDto: {
            id: string;
            /** @description The parent of a deleted subtask. Null for a task with no parent. */
            parent_id: string | null;
        };
        TaskDto: {
            /**
             * @description The agents staffed on the task, one per column of its goal's
             *     workflow, in the order the orchestrator listed them. What each one can
             *     do is the skills it carries.
             */
            agents: components["schemas"]["TaskAgentDto"][];
            /**
             * @description The base in effect, which the branch starts from and lands on: the
             *     base branch named at the create of the goal, or of a task without a
             *     goal, else the base branch of the repository as it stands now. Empty
             *     only from a daemon of an older release, which sends none.
             * @example main
             */
            base_branch: string;
            /** @description The branch every column works on, in the one worktree the task has. */
            branch: string;
            created_at: string;
            /** @description Ids of tasks that must finish before this one starts. */
            depends_on: string[];
            description: string;
            execution_context?: components["schemas"]["TaskExecutionContext"] | null;
            goal_id?: string | null;
            /**
             * @description The host the task runs on: `local` for a task on the goal's own
             *     daemon, else the name of a host (`GET /v1/hosts`).
             * @example local
             */
            host?: string;
            /**
             * @description The durable id of the daemon that runs the task: this daemon's own id
             *     for local work, else the id of the worker, as its
             *     `execution_owner` and `/v1/remote-tasks/protocol` give it.
             */
            host_daemon_id?: string;
            /**
             * @description True while the daemon has still to choose the host of a task that
             *     names none. It chooses when the task can start, and `host` is `local`
             *     until then.
             */
            host_pending?: boolean;
            /**
             * @description True while source progress is stale after host or event-stream loss.
             *     The source keeps the last acknowledged worker state.
             *     Direct local and worker reads retain their established semantics.
             */
            host_unreachable?: boolean;
            id: string;
            /**
             * @description The issue that the task came from. Null for a task that came from none,
             *     and for each subtask.
             * @example https://github.com/acme/widgets/issues/12
             */
            issue_url: string | null;
            /**
             * @description How the task lands, fixed at its creation: `merge` for a squash merge
             *     onto its base, `pr` for a request into it.
             */
            landing: components["schemas"]["Landing"];
            /**
             * @description The members of the parallel step that the task is on, in the order of
             *     its list, each with its state. Empty on each other step.
             */
            members: components["schemas"]["TaskMemberDto"][];
            /** @description The commit the task landed as, where its last column reported one. */
            merge_commit?: string | null;
            operation?: components["schemas"]["PrOperation"] | null;
            /**
             * @description The id of the task that this subtask belongs to. Null for a task with
             *     no parent.
             */
            parent_id: string | null;
            /**
             * @description The fan-out step of the parent that the subtask belongs to. Null for
             *     a task with no parent.
             */
            parent_step: string | null;
            /**
             * @description URL of the pull or merge request the task's landing step opened,
             *     once it has; null for a task landed directly. On a review or babysit task
             *     (one with an `operation`) that opened none, the request it works on, in
             *     the response only.
             */
            pr_url?: string | null;
            /**
             * @description Why a `failed` or `cancelled` task ended — an agent's own `fail_task`
             *     reason, a dependency that never landed, a cancelled goal. For a task
             *     that has not ended, why it waits to start or to start its next
             *     column, for example "Waiting: host malvarez is over capacity (memory
             *     92 %)" (hosts). While `wait` is `approval`, the report of the agent
             *     that passed the step. Null otherwise, and for an ending nobody gave a
             *     reason for.
             */
            reason?: string | null;
            /** @description Id of the repository the task works in, one of its goal's. */
            repo_id: string;
            /**
             * @description Ids of the dependencies the task started on, before they finished
             *     (goal-and-task-lifecycle, "Stacked upstreams of a task"), that have not
             *     finished yet. Empty for every other task, and once every one of them has
             *     finished.
             */
            stacked_on?: string[];
            /** @description Set when the agent went idle without advancing the task. */
            stalled: boolean;
            status: components["schemas"]["TaskStatus"];
            /**
             * @description The column of its goal's workflow the task is in while it is
             *     `in_progress`; null before its first column and once it has ended.
             */
            step?: string | null;
            steps?: components["schemas"]["WorkflowStepDto"][];
            /**
             * @description One entry for each fan-out step of the task, in the order of its
             *     steps. Empty for a task with no fan-out step.
             */
            subtasks: components["schemas"]["SubtaskCountDto"][];
            title: string;
            /** @description The first agent session of a provisionally titled standalone task. */
            title_session_id?: string | null;
            /** @description Where the title came from when the user omitted it. */
            title_source?: string | null;
            /**
             * @description The usage of the task and of each subtask below it, at each depth.
             *     Equal to the total of `usage` for a task with no subtask.
             */
            tree_usage: components["schemas"]["TokenUsageDto"];
            updated_at: string;
            /** @description What the agents of this task have spent between them. */
            usage: components["schemas"]["TaskUsageDto"];
            wait: components["schemas"]["TaskWait"] | null;
            workflow?: string | null;
            worktree_path?: string | null;
        };
        /** @description Worker context sufficient for task inspection without a local goal. */
        TaskExecutionContext: {
            authorized: boolean;
            /**
             * Format: int64
             * @description The source-authorized revision. It remains stable through task retries.
             */
            authorized_revision?: number | null;
            /** @description Persistent daemon ID of the worker that owns execution. */
            execution_owner: string;
            /** @description The move that made this copy, empty where no move made it (hosts). */
            move_id?: string;
            /**
             * Format: int64
             * @description Draft edits advance this revision. Authorization must name this revision.
             */
            revision: number;
            /** @description Source identity for goal-less work. Goal work uses source_goal.daemon_id. */
            source_daemon_id?: string | null;
            source_goal?: components["schemas"]["SourceGoalReference"] | null;
            workflow: components["schemas"]["TaskWorkflowContext"];
        };
        /** @description One member of the parallel step that a task is on. */
        TaskMemberDto: {
            /** @example review-code */
            id: string;
            /** @description What its agent passed it or failed it with. Null while it runs. */
            report?: string | null;
            status: components["schemas"]["MemberStatus"];
            title: string;
        };
        /** @description One page of `GET /v1/tasks`, newest task first. */
        TaskPageDto: {
            /**
             * @description The durable id of the daemon that answers: the `host_daemon_id` of
             *     each row that names none.
             */
            daemon_id: string;
            /** @description The `cursor` that continues after this page; null on the last one. */
            next_cursor?: string | null;
            tasks: components["schemas"]["TaskRowDto"][];
            /** @description How many tasks the filters leave, over every page. */
            total: number;
        };
        /** @description What the one agent of a task with no workflow runs on. */
        TaskRowAgentDto: {
            /** @description Absent where the agent runs the model at its own effort. */
            effort?: string | null;
            /**
             * @description `<agent>:<model>`.
             * @example codex-acp:o3
             */
            model: string;
        };
        /** @description The part of [`TaskExecutionContext`] that a list reads. */
        TaskRowContext: {
            /** @description Persistent daemon ID of the worker that owns execution. */
            execution_owner: string;
            /** @description The source of a task that has no goal. */
            source_daemon_id?: string | null;
            source_goal?: components["schemas"]["TaskRowGoal"] | null;
        };
        /**
         * @description One row of `GET /v1/tasks`: what a list, the board and the CLI table show
         *     of a task. `GET /v1/tasks/{id}` gives the rest: the description, the
         *     agents and what each one spent. A row leaves out each field that is null,
         *     false or empty.
         */
        TaskRowDto: {
            agent?: components["schemas"]["TaskRowAgentDto"] | null;
            branch: string;
            created_at: string;
            /** @description Ids of tasks that must finish before this one starts. */
            depends_on?: string[];
            execution_context?: components["schemas"]["TaskRowContext"] | null;
            /** @description Absent for a task with no goal. */
            goal_id?: string | null;
            /**
             * @description The host the task runs on; absent for `local`.
             * @example worker
             */
            host?: string;
            /**
             * @description The durable id of the daemon that runs the task; absent for the daemon
             *     that answers the page, whose id is `TaskPageDto.daemon_id`.
             */
            host_daemon_id?: string | null;
            /** @description The daemon has still to choose the host. */
            host_pending?: boolean;
            /** @description The source progress is stale after a loss of the host. */
            host_unreachable?: boolean;
            id: string;
            /** @description How the task lands (`TaskDto.landing`). */
            landing: components["schemas"]["Landing"];
            /** @description The latest RFC 3339 activity of a session of this task, ended sessions included. */
            last_activity_at?: string | null;
            /**
             * @description The members of the parallel step that the task is on
             *     (`TaskDto.members`), with no report.
             */
            members?: components["schemas"]["TaskRowMemberDto"][];
            operation?: components["schemas"]["PrOperation"] | null;
            /** @description The parent of a subtask (`TaskDto.parent_id`). */
            parent_id?: string | null;
            /** @description The fan-out step of a subtask (`TaskDto.parent_step`). */
            parent_step?: string | null;
            /** @description The pull or merge request of the task (`TaskDto.pr_url`). */
            pr_url?: string | null;
            /** @description Why the task ended, or why it waits (`TaskDto.reason`). */
            reason?: string | null;
            /** @description An agent of the task has a live session. */
            running?: boolean;
            /** @description Ids of the unfinished dependencies the task started on. */
            stacked_on?: string[];
            /** @description The agent went idle without advancing the task. */
            stalled?: boolean;
            status: components["schemas"]["TaskStatus"];
            /** @description The column the task is in while it is `in_progress`. */
            step?: string | null;
            /** @description The columns of a task that has no goal here to read them from. */
            steps?: components["schemas"]["TaskRowStepDto"][];
            /** @description The subtasks of each fan-out step, counted (`TaskDto.subtasks`). */
            subtasks?: components["schemas"]["SubtaskCountDto"][];
            title: string;
            tree_usage?: components["schemas"]["TokenUsageDto"] | null;
            updated_at: string;
            /** @description What the agents of this task have spent between them. */
            usage: components["schemas"]["TokenUsageDto"];
            wait?: components["schemas"]["TaskWait"] | null;
        };
        /** @description The goal of a worker's task, on the daemon that owns the goal. */
        TaskRowGoal: {
            daemon_id: string;
            goal_id: string;
            title: string;
        };
        /** @description One member of the parallel step that a task is on, in a list. */
        TaskRowMemberDto: {
            id: string;
            status: components["schemas"]["MemberStatus"];
            title: string;
        };
        /** @description One column of a [`TaskRowDto`]. */
        TaskRowStepDto: {
            /** @description A daemon of the release before gives none: it has agent steps alone. */
            form: components["schemas"]["StepForm"];
            /** @description The gates of the column, in the order of the document. */
            gates?: components["schemas"]["StepGate"][];
            id: string;
            /** @description The members of a parallel step, in the order of its list. */
            members?: components["schemas"]["TaskRowStepMemberDto"][];
            /** @description The column whose session this one shares. */
            session?: string | null;
            title: string;
        };
        /** @description One member of a parallel step of a task, in a list. */
        TaskRowStepMemberDto: {
            id: string;
            title: string;
        };
        /**
         * @description Task lifecycle status.
         * @enum {string}
         */
        TaskStatus: "pending" | "ready" | "in_progress" | "finished" | "cancelled" | "failed";
        TaskTransitionDto: {
            actor: string;
            created_at: string;
            from_status: string;
            /** @description The column the task left, where the move crossed columns. */
            from_step?: string | null;
            id: string;
            reason?: string | null;
            to_status: string;
            /** @description The column the task entered. */
            to_step?: string | null;
        };
        /**
         * @description Payload of `task_updated`: the task as it now stands, plus the audit row
         *     when the update was a status transition.
         */
        TaskUpdatedDto: {
            task: components["schemas"]["TaskDto"];
            transition?: components["schemas"]["TaskTransitionDto"] | null;
        };
        /**
         * @description What a task cost, by who spent it: one entry per agent that has a session
         *     on the task, and the total of every session on it.
         */
        TaskUsageDto: {
            /**
             * @description One entry per agent that has a session on the task, every run of it
             *     summed, in column order. An agent whose session has yet to report
             *     anything is listed with zeros; one that has never been spawned is not
             *     listed at all.
             */
            agents: components["schemas"]["AgentUsageDto"][];
            /** @description Every session on the task summed, whatever its column. */
            total: components["schemas"]["TokenUsageDto"];
        };
        /**
         * @description What a task in progress waits for on its step, after the agent of the step
         *     passed it. No agent of the task has work meanwhile.
         * @enum {string}
         */
        TaskWait: "approval" | "subtasks";
        /** @description Saved workflow columns; catalog edits do not change these columns. */
        TaskWorkflowContext: {
            name: string;
            steps: components["schemas"]["WorkflowStepDto"][];
        };
        /**
         * @description What a client sends over `GET /v1/sessions/{id}/console/terminal`, the
         *     session's console as a terminal: one of these per JSON text frame.
         *
         *     The daemon draws the console into the terminal the client emulates, so
         *     the first message is the terminal's size, and every change of it is
         *     another. A key, a paste and a mouse event are what the terminal read, as
         *     the console takes them; the daemon reads nothing else. The console asks
         *     the terminal for the mouse as it opens, so a terminal that reports it
         *     sends `mouse` messages.
         */
        TerminalClientMessage: {
            /** Format: int32 */
            cols: number;
            /** Format: int32 */
            rows: number;
            /** @enum {string} */
            type: "resize";
        } | {
            code: components["schemas"]["TerminalKey"];
            modifiers?: components["schemas"]["TerminalModifier"][];
            /** @enum {string} */
            type: "key";
        } | {
            text: string;
            /** @enum {string} */
            type: "paste";
        } | {
            /** Format: int32 */
            col: number;
            kind: components["schemas"]["TerminalMouse"];
            /** Format: int32 */
            row: number;
            /** @enum {string} */
            type: "mouse";
        };
        /**
         * @description The key a [`TerminalClientMessage::Key`] names: crossterm's `KeyCode`,
         *     as far as the console reads it. A printable character is
         *     `{"char": "a"}`, a function key `{"f": 5}`, and every other key its name.
         */
        TerminalKey: {
            char: string;
        } | {
            /** Format: int32 */
            f: number;
        } | "enter" | "backspace" | "tab" | "back_tab" | "esc" | "left" | "right" | "up" | "down" | "home" | "end" | "page_up" | "page_down" | "delete" | "insert";
        /**
         * @description A modifier held with a key: crossterm's `KeyModifiers`, one flag each.
         * @enum {string}
         */
        TerminalModifier: "shift" | "control" | "alt" | "super" | "hyper" | "meta";
        /**
         * @description What a [`TerminalClientMessage::Mouse`] did: one step of the wheel up or
         *     down, or a press of the left button.
         * @enum {string}
         */
        TerminalMouse: "wheel_up" | "wheel_down" | "click";
        /**
         * @description What the daemon sends over `GET /v1/sessions/{id}/console/terminal` as a
         *     JSON text frame, beside the binary frames of terminal bytes.
         */
        TerminalServerMessage: {
            status: components["schemas"]["SessionStatus"];
            /** @enum {string} */
            type: "status";
        };
        /**
         * @description One permission request to score with the AI permission model, without
         *     selecting an ACP option or recording an approval.
         */
        TestAiPermissionRequest: {
            /** @description The raw JSON input the model sees in compact form. */
            input: unknown;
            /** @description The tool call kind the model sees. */
            kind?: string | null;
            /** @description The paths the tool call touches, as an agent sends them in `locations`. */
            locations?: string[] | null;
            /** @description The option names the model sees. */
            options?: string[] | null;
            /**
             * @description The tool call title the model sees, such as `git status` or
             *     `Read /etc/hosts`, not the tool name.
             */
            tool: string;
            /** @description The workspace used to derive whether a path is outside it. */
            workspace?: string | null;
        };
        /**
         * @description The AI permission model's score for a request, held to the current
         *     thresholds.
         */
        TestAiPermissionResponse: {
            /** @description Why the model did not answer. */
            ai_error?: string | null;
            /**
             * Format: double
             * @description Danger at or below this value is allowed.
             */
            allow_threshold: number;
            /** @description The first cap that changed an allow into an ask. */
            cap?: string | null;
            /**
             * Format: double
             * @description The model's normalized danger score when it answered.
             */
            danger?: number | null;
            /**
             * Format: double
             * @description Danger at or above this value is denied.
             */
            deny_threshold: number;
            /** @description `allow`, `ask`, or `deny` when the model answered. */
            label?: string | null;
            /** @description The derived operation hint, when one is known. */
            operation?: string | null;
            /** @description The model's probabilities for the decision question. */
            probabilities?: unknown;
            /** @description The ordered risk tags derived from the complete request. */
            risk_tags?: string[] | null;
        };
        /** @description Text the agent thought. */
        ThoughtStepDto: {
            content: components["schemas"]["ContentBlockDto"][];
            created_at: string;
            id: string;
            lane: string;
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            streaming: boolean;
            turn_id: string;
        };
        /**
         * @description Tokens spent, as the agents' own transcripts report them, and their cost.
         *
         *     A counter is always present and always a number: nothing reported is zero,
         *     not null. Only the cost can be null.
         */
        TokenUsageDto: {
            /**
             * Format: int64
             * @description The subset of `input_tokens` written to the prompt cache, so never
             *     added to it. No cache read is counted here.
             */
            cache_write_input_tokens: number;
            /**
             * Format: int64
             * @description The subset of `input_tokens` served from the prompt cache, so never
             *     added to it.
             */
            cached_input_tokens: number;
            /**
             * @description Whether a part of `cost_usd` was computed after the fact, for usage
             *     from before the daemon kept costs.
             */
            cost_estimated: boolean;
            /**
             * Format: double
             * @description The cost in USD: what the agent reported, else what the tokens cost at
             *     the prices of the time. Null where no part has a cost; a total adds
             *     only the parts that have one.
             */
            cost_usd: number | null;
            /**
             * Format: int64
             * @description Prompt tokens, cache reads and cache writes included.
             */
            input_tokens: number;
            /**
             * Format: int64
             * @description Completion tokens, thinking and reasoning included.
             */
            output_tokens: number;
        };
        /**
         * @description The full detail of one `tool_call` step: what
         *     `GET /v1/sessions/{id}/trajectory/items/{item_id}` answers. A change of
         *     the step's `detail_rev` tells a client to read it again.
         */
        ToolCallDetailDto: {
            detail: components["schemas"]["ToolDetailDto"];
            /**
             * Format: int64
             * @description The `detail_rev` of the step this detail stands at.
             */
            detail_rev: number;
            /** @description The id of the step: the stored event that opened the call. */
            id: string;
            kind?: string | null;
            raw?: components["schemas"]["RawToolDto"] | null;
            status: components["schemas"]["ToolCallStatus"];
            terminal?: components["schemas"]["CommandDetailDto"] | null;
            title: string;
            tool_call_id: string;
        };
        /** @enum {string} */
        ToolCallStatus: "pending" | "running" | "completed" | "failed" | "cancelled" | "interrupted";
        ToolCallStepDto: {
            created_at: string;
            /**
             * Format: int64
             * @description Grows each time the call's detail changes.
             */
            detail_rev: number;
            diff_stat?: components["schemas"]["DiffStatDto"] | null;
            ended_at?: string | null;
            id: string;
            /**
             * @description The ACP kind: `read`, `edit`, `delete`, `move`, `search`, `execute`,
             *     `think`, `fetch`, `switch_mode` or `other`.
             */
            kind?: string | null;
            lane: string;
            locations: components["schemas"]["LocationDto"][];
            /** @description The id of the permission step that asked about this call. */
            permission?: string | null;
            /**
             * Format: int64
             * @description The place of the step in its turn (trajectory, "Place of a step").
             */
            place?: number | null;
            /** @description The start of what the call gave back. */
            preview?: string | null;
            started_at: string;
            status: components["schemas"]["ToolCallStatus"];
            /** @description What the call is about: the command, the path, the pattern or the URL. */
            subject?: string | null;
            title: string;
            tool_call_id: string;
            turn_id: string;
        };
        /** @description The detail of a call by its kind, tagged by `type`. */
        ToolDetailDto: (components["schemas"]["CommandDetailDto"] & {
            /** @enum {string} */
            type: "command";
        }) | (components["schemas"]["DiffDetailDto"] & {
            /** @enum {string} */
            type: "diff";
        }) | (components["schemas"]["FileDetailDto"] & {
            /** @enum {string} */
            type: "file";
        }) | (components["schemas"]["SearchDetailDto"] & {
            /** @enum {string} */
            type: "search";
        }) | (components["schemas"]["FetchDetailDto"] & {
            /** @enum {string} */
            type: "fetch";
        }) | (components["schemas"]["GenericDetailDto"] & {
            /** @enum {string} */
            type: "generic";
        });
        /** @description One change of a trajectory, tagged by `op`. */
        TrajectoryOpDto: {
            /** @enum {string} */
            op: "turn_upsert";
            turn: components["schemas"]["TurnDto"];
        } | {
            /** @enum {string} */
            op: "item_upsert";
            step: components["schemas"]["StepDto"];
        } | {
            item_id: string;
            /** @enum {string} */
            op: "text_append";
            text: string;
            turn_id: string;
        } | {
            item_id: string;
            /** @enum {string} */
            op: "item_remove";
            turn_id: string;
        } | {
            /** @enum {string} */
            op: "plan_upsert";
            plan: components["schemas"]["PlanDto"];
        } | {
            /** @enum {string} */
            op: "subagent_upsert";
            subagent: components["schemas"]["SubagentStepDto"];
        } | {
            /** @enum {string} */
            op: "session_patch";
            session: components["schemas"]["SessionStateDto"];
        };
        /**
         * @description A session's trajectory: what `GET /trajectory` answers, and the
         *     `snapshot` frame of `/trajectory/stream`.
         */
        TrajectorySnapshotDto: {
            /** @description Whether older turns exist: `?before=<turns[0].id>` reads them. */
            has_older: boolean;
            plans: components["schemas"]["PlanDto"][];
            /**
             * Format: int64
             * @description The revision this snapshot stands at. The first update of a stream
             *     carries the next one.
             */
            rev: number;
            session: components["schemas"]["SessionStateDto"];
            subagents: components["schemas"]["SubagentStepDto"][];
            /** @description Oldest first. */
            turns: components["schemas"]["TurnDto"][];
        };
        /** @description One page of the steps of a turn. */
        TrajectoryStepsDto: {
            /**
             * Format: int64
             * @description How many steps come before these.
             */
            earlier_steps: number;
            /** @description Oldest first. */
            steps: components["schemas"]["StepDto"][];
        };
        /** @description One `update` frame of `/trajectory/stream`. */
        TrajectoryUpdateDto: {
            ops: components["schemas"]["TrajectoryOpDto"][];
            /**
             * Format: int64
             * @description One more than the revision before it.
             */
            rev: number;
        };
        TransitionRequest: {
            /**
             * @description The commit the task landed as, where `to` is `finished` and a column
             *     reported one.
             */
            merge_commit?: string | null;
            reason?: string | null;
            to: components["schemas"]["TaskStatus"];
        };
        /** @enum {string} */
        TreeEntryChange: "added" | "modified" | "deleted" | "renamed";
        /** @description One file of a [`WorktreeTreeDto`]. */
        TreeEntryDto: {
            change?: components["schemas"]["TreeEntryChange"] | null;
            /** @description The path a renamed file had at the base, else null. */
            from_path?: string | null;
            kind: components["schemas"]["TreeEntryKind"];
            /**
             * @description A path that is not UTF-8, or starts with `"`, is quoted as Git quotes
             *     it: `"caf\351"`. Pass it back as it is.
             */
            path: string;
        };
        /** @enum {string} */
        TreeEntryKind: "file" | "symlink" | "submodule";
        /**
         * @description Where the webhook tunnel stands (webhooks-and-tunnel).
         * @enum {string}
         */
        TunnelState: "up" | "down" | "off";
        /** @description One turn: a prompt and everything the agent did for it. */
        TurnDto: {
            activity: components["schemas"]["ActivityDto"];
            /** @description The last message of the session's own agent in the turn. */
            answer: components["schemas"]["ContentBlockDto"][];
            /** @description The message step that supplies the answer. */
            answer_step_id: string | null;
            /**
             * @description What waits on a person, and the errors, whatever the state of the
             *     turn: the pending permissions and open questions the read loaded,
             *     newest first, then the newest 20 errors, newest first.
             */
            attention: components["schemas"]["StepDto"][];
            /**
             * Format: int64
             * @description How many attention steps of the turn `attention` does not hold: the
             *     waiting steps past the read's limit, and the errors past 20. The
             *     steps route of the turn returns each of them.
             */
            attention_more: number;
            /**
             * Format: int64
             * @description How many steps come before `steps`: the steps route pages them.
             */
            earlier_steps: number;
            ended_at?: string | null;
            /**
             * @description The id of the stored event that opened the turn: its prompt, or the
             *     first event of a session before its first prompt.
             */
            id: string;
            lane: string;
            /** @description The newest active tool in the main lane, including before the step window. */
            newest_running_tool_title?: string | null;
            /**
             * @description The warning notes and the compactions of the turn, newest first, up
             *     to 20, whatever the state of the turn. A compaction shows the status
             *     and the summary of its newest update.
             */
            notices: components["schemas"]["StepDto"][];
            /**
             * Format: int64
             * @description How many warning notes and compactions of the turn `notices` does
             *     not hold. The steps route of the turn returns each of them.
             */
            notices_more: number;
            prompt?: components["schemas"]["PromptDto"] | null;
            /**
             * @description The lane of the turn in order, oldest first: each message, each
             *     question, and each run of the steps between them. Past the newest 20
             *     messages and questions, one leading run holds the older part.
             */
            segments: components["schemas"]["TurnSegmentDto"][];
            /**
             * @description The message and question steps that `segments` names, oldest first.
             *     A `turn_upsert` carries none: they change by `item_upsert`.
             */
            shown: components["schemas"]["StepDto"][];
            started_at: string;
            state: components["schemas"]["TurnState"];
            /**
             * @description The last steps of a running turn, oldest first. A closed turn
             *     carries none.
             */
            steps: components["schemas"]["StepDto"][];
            /** @description The ACP stop reason, once a `stop` ended the turn. */
            stop_reason?: string | null;
        };
        /** @description One entry of a turn's lane, tagged by `type`. */
        TurnSegmentDto: {
            id: string;
            /** @enum {string} */
            type: "message";
        } | {
            id: string;
            /** @enum {string} */
            type: "question";
        } | (components["schemas"]["RunSegmentDto"] & {
            /** @enum {string} */
            type: "run";
        });
        /** @enum {string} */
        TurnState: "running" | "completed" | "cancelled" | "failed" | "interrupted";
        /** @description Body of `PUT /v1/agents/{id}`: the whole new flag list, empty included. */
        UpdateAgentConfigRequest: {
            extra_flags: string[];
        };
        /** @description Body of `PUT /v1/ai-gateways/{name}`: the whole row. */
        UpdateAiGatewayRequest: {
            /** @description Absent keeps the stored key. An empty string clears it. */
            api_key?: string | null;
            base_url: string;
        };
        /** @description Partial update of the AI permission settings; an absent field stays unchanged. */
        UpdateAiPermissionsRequest: {
            /**
             * Format: double
             * @description Danger at or below this value is allowed. Values outside 0 to 1 are refused.
             */
            allow_threshold?: number | null;
            /**
             * Format: double
             * @description Danger at or above this value is denied. Values outside 0 to 1 are refused.
             */
            deny_threshold?: number | null;
            /** @description `true` is refused unless the gateway lists the model as a decision model. */
            enabled?: boolean | null;
            /** @description The name of an AI gateway; `null` clears it. Absent = unchanged. */
            gateway?: string | null;
            /** @description The id of a model of that gateway; `null` clears it. Absent = unchanged. */
            model?: string | null;
        };
        UpdateDashboardRequest: {
            document: unknown;
        };
        /** @description Widen a row to every repository, or narrow it back to its own. */
        UpdateLearnedPermissionRequest: {
            scope: components["schemas"]["LearnedPermissionScope"];
        };
        /** @description Partial update; absent fields stay unchanged. */
        UpdateRepositoryRequest: {
            auto_merge?: boolean | null;
            base_branch?: string | null;
            /** @description Absent = unchanged. */
            default_workflow?: string | null;
            /** @description New description, or empty to clear it. Absent = unchanged. */
            description?: string | null;
            forge?: components["schemas"]["ForgeUpdate"] | null;
            landing?: components["schemas"]["Landing"] | null;
            path?: string | null;
            permission_mode?: components["schemas"]["PermissionMode"] | null;
            specification?: components["schemas"]["SpecificationTool"] | null;
        };
        /** @description Explicit updates use the selected worker's saved SSH connection. */
        UpdateRequest: {
            source?: components["schemas"]["BinarySource"] | null;
            tools?: components["schemas"]["SetupTools"] | null;
        };
        /** @description Partial update; absent fields stay unchanged. */
        UpdateSkillRequest: {
            /**
             * @description The new document. Absent = unchanged; putting a built-in back on the
             *     text Ariadne ships is `POST /v1/skills/{name}/document/reset`.
             */
            document?: string | null;
            /** @description Complete supporting-file snapshot. Absent leaves existing files unchanged. */
            files?: components["schemas"]["SkillFile"][] | null;
        };
        /** @description Partial update; only allowed while the task is pending, ready or failed. */
        UpdateTaskRequest: {
            /**
             * @description The whole staffing, replaced: every column is staffed afresh, with
             *     the skills and the model it names. The way to staff a column a task
             *     lacks before it is retried.
             */
            agents?: components["schemas"]["AgentAssignment"][] | null;
            /** @description The whole dependency list, replaced. */
            depends_on?: string[] | null;
            description?: string | null;
            title?: string | null;
        };
        /** @description Partial update; absent fields stay unchanged. */
        UpdateWorkflowRequest: {
            /**
             * @description The new document. Absent = unchanged; putting a built-in back on the
             *     text Ariadne ships is `POST /v1/workflows/{name}/reset`.
             */
            document?: string | null;
        };
        /** @description The stored state of one model after a batch. */
        UpdatedModelDto: {
            enabled: boolean;
            id: string;
            rank: components["schemas"]["ModelRank"] | null;
        };
        /** @description Response of `GET /v1/version`. */
        VersionResponse: {
            /** @example ariadned */
            name: string;
            /** @description Managed binary directory on the daemon machine, if the running release matches it. */
            release_prefix?: string | null;
            release_repository?: string | null;
            release_target?: string | null;
            /** @example 0.1.0 */
            version: string;
        };
        /** @description Public hook status. The hook secret is never serialized. */
        WebhookDto: {
            error?: string | null;
            /**
             * @description Why the last fetch of the repository's requests failed, or null once
             *     one works: what says polling works, where no hook is live.
             */
            fetch_error?: string | null;
            last_delivery_at?: string | null;
            /**
             * @description Whether the forge refused the last hook registration for rights: the
             *     account lacks admin rights on the repository, or the forge token lacks
             *     the hook scope. The repository polls, and each timer fetch retries it.
             */
            rights_refused?: boolean;
            state: string;
            url?: string | null;
        };
        WorkflowDto: {
            /**
             * @description Whether Ariadne ships this workflow. A built-in is reset rather than
             *     deleted; a workflow of the user's own is deleted rather than reset.
             */
            builtin: boolean;
            created_at: string;
            /** @description The `description` of the document, where it has one. */
            description?: string | null;
            /** @description The effective document: the override, or the text Ariadne ships. */
            document: string;
            invalid?: components["schemas"]["InvalidWorkflowDto"] | null;
            /**
             * @description Kebab-case; the `name` of the document.
             * @example develop-review-land
             */
            name: string;
            /** @description `document`, parsed into its entries. Empty where it does not parse. */
            steps: components["schemas"]["WorkflowEntryDto"][];
            updated_at: string;
        };
        /**
         * @description One entry of a list of steps of a workflow document. `form` tells the two
         *     apart.
         */
        WorkflowEntryDto: components["schemas"]["WorkflowStepDto"] | components["schemas"]["WorkflowIncludeDto"];
        /** @description An entry that the steps of another workflow take the place of. */
        WorkflowIncludeDto: {
            form: components["schemas"]["IncludeForm"];
            /**
             * @description The name of the workflow.
             * @example develop-review-land
             */
            workflow: string;
        };
        /** @description One member of a parallel step: the work of one agent. */
        WorkflowMemberDto: {
            description: string;
            /** @description Kebab-case, unique within the list that holds the parallel step. */
            id: string;
            ranks: components["schemas"]["ModelRank"][];
            skills: string[];
            title: string;
        };
        /** @description One step of a workflow, or of the saved steps of a goal or a task. */
        WorkflowStepDto: {
            description: string;
            /** @description A daemon of the release before gives none: it has agent steps alone. */
            form: components["schemas"]["StepForm"];
            /**
             * @description What the step waits for before the next one starts, in the order of
             *     the document: none, one or two gates.
             */
            gates: components["schemas"]["StepGate"][];
            /**
             * @description Kebab-case, unique within its list of steps.
             * @example develop
             */
            id: string;
            /** @description The members of a parallel step. Null for an agent step. */
            members: components["schemas"]["WorkflowMemberDto"][] | null;
            /**
             * @description The capability band the step allows: every `ModelRank` planning may
             *     staff it on, unordered. Empty where the document named none.
             */
            ranks: components["schemas"]["ModelRank"][];
            /**
             * @description The earlier column whose session this column runs in, where the
             *     document named one.
             */
            session?: string | null;
            /** @description The skills an agent on this step loads. */
            skills: string[];
            /** @description The steps of each subtask of a fan-out step. Null for each other step. */
            subflow: components["schemas"]["WorkflowEntryDto"][] | null;
            /**
             * @description The display title.
             * @example Develop
             */
            title: string;
        };
        /**
         * @description The files of a change: each one at the head, and each one deleted since
         *     the base.
         */
        WorktreeTreeDto: {
            /**
             * @description The merge base the changes are relative to. Git's empty tree where the
             *     head shares no commit with its base.
             */
            base_sha: string;
            /** @description Sorted by path. */
            entries: components["schemas"]["TreeEntryDto"][];
            /** @description The commit the files are read at. */
            head_sha: string;
        };
    };
    responses: never;
    parameters: never;
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    "acp-agents_list": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AcpAgentDto"][];
                };
            };
        };
    };
    "acp-agents_set_status": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AgentSetStatusDto"];
                };
            };
        };
    };
    "acp-agents_put_set": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AgentSetDto"];
            };
        };
        responses: {
            /** @description the set is saved */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AgentSetStatusDto"];
                };
            };
            /** @description an agent of the set is refused, and nothing changed */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "acp-agents_refresh": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AcpAgentDto"][];
                };
            };
        };
    };
    "acp-agents_icon": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description the agent's registry id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description the agent's icon image bytes */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the agent's icon URL is not HTTP or HTTPS */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description agent or icon not found */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description upstream icon fetch failed or returned a non-image */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "acp-agents_install": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description the agent's registry id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description the version of the index is installed already */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AcpAgentDto"];
                };
            };
            /** @description the install started */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AcpAgentDto"];
                };
            };
            /** @description `unknown_agent` */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description `custom_agent`, `agent_installed`, `agent_busy` or `agent_managed` */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "acp-agents_uninstall": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description the agent's registry id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AcpAgentDto"];
                };
            };
            /** @description `unknown_agent` or `agent_not_installed` */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description `agent_busy`, `agent_in_use` or `agent_managed` */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "acp-agents_upgrade": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description the agent's registry id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description the upgrade started */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AcpAgentDto"];
                };
            };
            /** @description `unknown_agent` or `agent_not_installed` */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description `custom_agent`, `agent_current`, `agent_busy` or `agent_managed` */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    agents_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AgentConfigDto"][];
                };
            };
        };
    };
    agents_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description the agent's registry id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateAgentConfigRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AgentConfigDto"];
                };
            };
            /** @description no installed or configured agent has the id, here or on any ready host */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "ai-gateways_list": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiGatewayDto"][];
                };
            };
        };
    };
    "ai-gateways_create": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateAiGatewayRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiGatewayDto"];
                };
            };
            /** @description a bad field; the message names it */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description the name exists */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    "ai-gateways_get": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiGatewayDto"];
                };
            };
            /** @description no gateway has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    "ai-gateways_update": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateAiGatewayRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiGatewayDto"];
                };
            };
            /** @description a bad field; the message names it */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    "ai-gateways_delete": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description no gateway has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    "ai-gateways_set_coding_models": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetCodingModelsRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiGatewayDto"];
                };
            };
            /** @description a model is not a chat model of the gateway; the message names it */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description no gateway has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description the gateway did not answer or refused; the message says why */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    "ai-gateways_models": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiGatewayModelsResponse"];
                };
            };
            /** @description no gateway has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description the gateway did not answer or refused; the message says why */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    attention_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AttentionListDto"];
                };
            };
        };
    };
    attention_dismiss: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description Attention item id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Item no longer exists */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_status: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ConfigSyncDto"];
                };
            };
        };
    };
    hosts_apply: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PortableConfigDto"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ConfigSyncDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    dashboards_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardDto"][];
                };
            };
        };
    };
    dashboards_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateDashboardRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardDto"];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    dashboards_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    dashboards_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateDashboardRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardDto"];
                };
            };
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    dashboards_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    dashboards_reset: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardDto"];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "ai-gateways_default_model": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DecisionModelDto"];
                };
            };
        };
    };
    "ai-gateways_set_default_model": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["DecisionModelDto"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DecisionModelDto"];
                };
            };
            /** @description the gateway or decision model is invalid */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description the request fields are missing or malformed */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description the gateway could not list its models */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    system_report: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The daemon's own environment */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DaemonReportDto"];
                };
            };
        };
    };
    events_list: {
        parameters: {
            query?: {
                /** @description Filter by session id. */
                session?: string | null;
                /** @description Filter by task id. */
                task?: string | null;
                /** @description Filter by a task and each subtask below it. Refused beside `task`. */
                tree?: string | null;
                /**
                 * @description Filter by goal id: every event whose session, or whose task, belongs
                 *     to that goal.
                 */
                goal?: string | null;
                /**
                 * @description Return events with an id less than this one, which is how a descending
                 *     page walks further back.
                 */
                before?: string | null;
                /**
                 * @description Which end of the recorded events the page is taken from (default
                 *     `asc`).
                 */
                order?: components["schemas"]["EventOrder"] | null;
                /** @description Return items with id greater than this. */
                after?: string | null;
                /** @description Max items to return (default 50, cap 200). */
                limit?: number | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AgentEventDto"][];
                };
            };
        };
    };
    events_stream: {
        parameters: {
            query?: {
                /** @description Only events belonging to this goal. */
                goal?: string | null;
                /** @description Only events belonging to this task. */
                task?: string | null;
                /**
                 * @description Only events belonging to this task or to a subtask below it. Refused
                 *     beside `task`.
                 */
                tree?: string | null;
                /**
                 * @description The persistent daemon ID of a source daemon that follows this stream.
                 *     The stream also carries `source_post` frames (`SourcePostDto`): the
                 *     posts of worker agents to the orchestrator of that source.
                 */
                source?: string | null;
                /**
                 * @description `v1` opens a link stream (daemon-link): only the frames of the source's
                 *     tasks, each with its ring position as `id`, then a `link` frame.
                 */
                link?: string | null;
                /**
                 * @description On a link stream, the position of the last frame the source applied.
                 *     The host sends each later frame again where its ring still holds it.
                 */
                after?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description SSE stream of domain events (text/event-stream). No replay on reconnect: refetch REST state first. A `heartbeat` event (HeartbeatDto) opens the connection and repeats every 15 idle seconds. A lagging client gets a final `resync` event (ResyncDto) and the connection is closed. `task_branch_updated` (TaskBranchDto) comes from the daemon's watch on the task branch rather than from a store write: it says a commit landed and the task's diff has moved. A stream with `source` also carries `source_post` (SourcePostDto). A stream with `link=v1` is a link stream: frames of the source's tasks only, positions as `id`, a replay from `after`, and a `link` frame (LinkDto). */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "text/event-stream": components["schemas"]["DomainEvent"];
                };
            };
        };
    };
    explanations_submit: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description explanation id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SubmitExplanationRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ExplanationDto"];
                };
            };
            /** @description no step, or anchors off the change, each one named */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the explanation does not run */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    fleet_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FleetStatesResponse"];
                };
            };
        };
    };
    hosts_put: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FleetStateDto"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ReceivedFleetStateDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the request carries a session header */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    repositories_detect: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["DetectForgeRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ForgeDetectionDto"] | null;
                };
            };
            /** @description not an absolute path, or not a git work tree */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    repositories_get_tunnel: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ForgeTunnelDto"];
                };
            };
        };
    };
    repositories_set_tunnel: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetTunnelRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ForgeTunnelDto"];
                };
            };
        };
    };
    goals_list: {
        parameters: {
            query?: {
                /**
                 * @description Filter by status: one status, or several comma-separated
                 *     (`status=active,completed`), matching goals in any of them.
                 * @example active,completed
                 */
                status?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GoalDto"][];
                };
            };
        };
    };
    goals_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateGoalRequest"];
            };
        };
        responses: {
            /** @description the oldest active goal linked to the same origin goal */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GoalDto"];
                };
            };
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GoalDto"];
                };
            };
            /** @description invalid request, such as a base that is no branch name */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description no such repository or workflow */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description every goal linked to the same origin goal has ended */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description invalid request fields, such as no `linked` */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_tasks_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                goal_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateTaskRequest"];
            };
        };
        responses: {
            /** @description the task the linked goal already holds for `origin_task_id` */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the goal is in planning, or no host can run the task */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the host of a far task did not answer */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GoalDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the goal is not finished yet; cancel it first */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_cancel: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GoalDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_complete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CompleteGoalRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GoalDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_plan_get: {
        parameters: {
            query?: {
                /** @description Read this revision. Omitted = the last one. */
                revision?: number | null;
            };
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PlanDocumentDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_save: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SavePlanDocumentRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PlanDocumentDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the goal is not in planning, or the base is not the last revision */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_approve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ApprovePlanDocumentRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PlanApprovalDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the goal is not in planning, or the revision is not the last one, has a problem or has no task */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the host of a far task did not answer */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_review: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ReviewPlanDocumentRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PlanReviewDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the goal is not in planning, has no live orchestrator, a review already runs, or the revision is not the last one */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    goals_set_title: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description goal id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetTitleRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GoalDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    system_health: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Daemon is healthy */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HealthResponse"];
                };
            };
        };
    };
    hosts_list_setups: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HostSetupDto"][];
                };
            };
        };
    };
    hosts_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HostDto"][];
                };
            };
        };
    };
    hosts_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateHost"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HostDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_models: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description host name, or `local` */
                host: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ModelDto"][];
                };
            };
            /** @description no host has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the host is not ready; the message names its status */
            503: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_patch: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PatchHost"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HostDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_reconnect: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description host name; not `local` */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HostDto"];
                };
            };
            /** @description the name is `local` */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description no configured host has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_setup_status: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SetupDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_setup: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetupRequest"];
            };
        };
        responses: {
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SetupDto"];
                };
            };
        };
    };
    hosts_discard_setup: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description no saved setup has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the setup is pending, running or complete */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_inspect_setup: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["InspectRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["InspectionDto"];
                };
            };
        };
    };
    hosts_resume_setup: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SetupDto"];
                };
            };
        };
    };
    hosts_review_setup: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetupRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SetupReviewDto"];
                };
            };
        };
    };
    hosts_skip_setup_step: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
                /** @description a failed `tool:`, `credential:` or `authentication:` step; not `tool:git` */
                step: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SetupDto"];
                };
            };
            /** @description the step cannot be skipped, or it has not failed */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description no saved setup has the name, or it has no such step */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the setup is pending or running */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_sync: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description host name; not `local` */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HostDto"];
                };
            };
            /** @description the name is `local` */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description no configured host has the name */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            /** @description the host is not ready; the message names its status */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    hosts_update_status: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SetupDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateRequest"];
            };
        };
        responses: {
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SetupDto"];
                };
            };
        };
    };
    hosts_version: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description Host name */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["VersionResponse"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            503: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    logs_snapshot: {
        parameters: {
            query?: {
                /** @description Return only the last N lines. */
                tail?: number | null;
                /**
                 * @description Only lines from this `service.name`.
                 * @example ariadned
                 */
                service?: string | null;
                /**
                 * @description Only lines at or above this level (`"info"`, `"warn"`, ...).
                 * @example warn
                 */
                level?: string | null;
                /**
                 * @description Only lines at or after this RFC 3339 timestamp.
                 * @example 2026-08-18T12:34:56.789012Z
                 */
                since?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["LogSnapshotResponse"];
                };
            };
        };
    };
    logs_stream: {
        parameters: {
            query?: {
                /** @description Return only the last N lines. */
                tail?: number | null;
                /**
                 * @description Only lines from this `service.name`.
                 * @example ariadned
                 */
                service?: string | null;
                /**
                 * @description Only lines at or above this level (`"info"`, `"warn"`, ...).
                 * @example warn
                 */
                level?: string | null;
                /**
                 * @description Only lines at or after this RFC 3339 timestamp.
                 * @example 2026-08-18T12:34:56.789012Z
                 */
                since?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description SSE stream of daemon log lines (text/event-stream). A `snapshot` event with the current tail (LogSnapshotResponse), then a `delta` event per new line (LogLineDto). A follower that falls too far behind is disconnected; reconnecting starts over from a fresh snapshot. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "text/event-stream": components["schemas"]["LogSnapshotResponse"];
                };
            };
        };
    };
    hosts_maintenance_status: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MaintenanceDto"];
                };
            };
        };
    };
    hosts_maintenance: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["MaintenanceRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MaintenanceDto"];
                };
            };
        };
    };
    models_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ModelDto"][];
                };
            };
        };
    };
    models_batch: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["BatchUpdateModelsRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BatchUpdateModelsResponse"];
                };
            };
            /** @description no models, or an id that is not `<agent>:<model>` */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description it would leave no enabled model in the local catalog, or `model_rank_fixed`: it ranks a model of an AI gateway */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description rank must be flagship, frontier, balanced, fast or local */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    models_set_enabled: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetModelEnabledRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ModelDto"];
                };
            };
            /** @description no such model on this daemon or any ready host */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description it is the last model left enabled */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    models_set_rank: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetModelRankRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ModelDto"];
                };
            };
            /** @description no such model on this daemon or any ready host */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description `model_rank_fixed`: a model of an AI gateway always has the rank local */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description rank must be flagship, frontier, balanced, fast or local */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    models_ranking: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ModelRankingDto"];
                };
            };
        };
    };
    models_sync: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SyncModelsRequest"];
            };
        };
        responses: {
            /** @description every entry stored */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description it would turn off the last model left enabled */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    permissions_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiPermissionsStatusDto"];
                };
            };
        };
    };
    permissions_update: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateAiPermissionsRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AiPermissionsStatusDto"];
                };
            };
            /** @description invalid thresholds, or a model that cannot be turned on; the message says why */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    permissions_test: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["TestAiPermissionRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TestAiPermissionResponse"];
                };
            };
            /** @description the AI permission model is off */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the tool is empty */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    permissions_list_learned: {
        parameters: {
            query?: {
                repository?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["LearnedPermissionsResponse"];
                };
            };
        };
    };
    permissions_record_learned: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RecordLearnedPermissionRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["LearnedPermissionDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    permissions_get_learned: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["LearnedPermissionDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    permissions_update_learned: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateLearnedPermissionRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["LearnedPermissionDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    permissions_delete_learned: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    models_price_table: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PriceTableDto"];
                };
            };
        };
    };
    "pull-requests_list": {
        parameters: {
            query?: {
                repo?: string | null;
                /** @description `reviewer` for the requests of others, `author` for the user's own. */
                role?: string | null;
                /** @description The task that opened the request. */
                task?: string | null;
                /**
                 * @description True for the requests that ask for the user's review
                 *     (reviewing-a-request), false for the ones that do not.
                 */
                requested?: boolean | null;
                /**
                 * @description Only the requests where every word of this text is in the number
                 *     (`#12`), the title, the description, the author or the head branch,
                 *     ignoring case.
                 */
                q?: string | null;
                /** @description The `next_cursor` of the page before this one; opaque. */
                cursor?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestPageDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_refresh": {
        parameters: {
            query?: {
                repo?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_get": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_comments": {
        parameters: {
            query?: {
                /** @description Only the threads that wait on an answer from the integration login. */
                unanswered_only?: boolean | null;
            };
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestCommentDto"][];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_comment": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                comment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestCommentDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_escalate": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                comment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["EscalateCommentRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestCommentDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_reply": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                comment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ReplyCommentRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestCommentDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_resolve": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                comment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestCommentDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_diff": {
        parameters: {
            query?: {
                /** @description Read the diff from this sha to the head, not from the base. */
                since?: string | null;
                /**
                 * @description Give `git diff --stat`, the changed files and their line counts,
                 *     not the unified diff.
                 */
                stat?: boolean | null;
                /** @description Narrow the diff to this path, relative to the repository root. */
                path?: string | null;
            };
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "text/plain": string;
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    explanations_of_pull_request: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description pull request id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ExplanationDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    explanations_start_of_pull_request: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description pull request id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StartExplanationRequest"];
            };
        };
        responses: {
            /** @description a kept explanation of the same change, model and effort */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ExplanationDto"];
                };
            };
            /** @description the explainer started */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ExplanationDto"];
                };
            };
            /** @description an empty model, or a model or an effort the host or its agent cannot run */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description one runs already, no worktree can be cut, or the agent does not start */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description a body with no model */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_pull_request_file": {
        parameters: {
            query: {
                /** @description The file, relative to the repository root. Required. */
                path: string | null;
            };
            header?: never;
            path: {
                /** @description pull request id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FileContentsDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_submit_review": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SubmitReviewRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestCommentDto"][];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_pull_request_tree": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description pull request id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorktreeTreeDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_protocol: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RemoteTaskProtocol"];
                };
            };
        };
    };
    tasks_read: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ReadRemoteTasksRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ReadRemoteTasksResponse"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "remote-tasks_put": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateRemoteTaskRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "remote-tasks_delete": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_authorize: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AuthorizeRemoteTaskRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_dependency_failure: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FailRemoteDependencyRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_post_from_source: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RemotePostRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PostReceiptDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_retry_dependency: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RetryRemoteDependencyRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_revoke: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RevokeRemoteTaskRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RevokeRemoteTaskResponse"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    repositories_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RepositoryDto"][];
                };
            };
        };
    };
    repositories_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateRepositoryRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RepositoryDto"];
                };
            };
            /** @description not an absolute path, not a git work tree, an unknown branch, a forge pin that is no catalog model, or an option value that is not permitted */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description this path and base branch are already registered, `ai` was asked for while the AI permission model is off, or the forge integration cannot be enabled */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    repositories_clone: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CloneRepositoryRequest"];
            };
        };
        responses: {
            /** @description the checkout was already registered on the branch */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RepositoryDto"];
                };
            };
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RepositoryDto"];
                };
            };
            /** @description a name or URL that cannot be used, a branch the checkout does not have, or an option value that is not permitted */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the destination holds other content, a path on the way is no real directory, or `gh` is not signed in to the forge host */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Git could not clone from the remote */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    repositories_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description repository id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RepositoryDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    repositories_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description repository id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateRepositoryRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RepositoryDto"];
                };
            };
            /** @description not an absolute path, not a git work tree, an unknown branch, a forge pin that is no catalog model, or an option value that is not permitted */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description this path and base branch are already registered, `ai` was asked for while the AI permission model is off, or the forge integration cannot be enabled */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    repositories_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description repository id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    issues_list: {
        parameters: {
            query?: {
                /** @description `me` filters to the forge login; `all` reads all open issues. */
                assigned?: string | null;
            };
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["IssueDto"][];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    issues_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                number: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["IssueDto"];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_search": {
        parameters: {
            query?: {
                q?: string;
            };
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestMatchDto"][];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_get_by_number": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                number: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestDto"];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_ask_babysit": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                number: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AskBabysitRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_ask_review": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                number: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AskReviewRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PullRequestDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_keeper_turn": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                number: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    "pull-requests_review_round": {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                number: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_list: {
        parameters: {
            query?: {
                /** @description Only sessions of this registry agent (`GET /v1/acp-agents`). */
                agent?: string | null;
                /** @description Filter by goal id. */
                goal?: string | null;
                /** @description Filter by task id. */
                task?: string | null;
                /** @description Filter by a task and each subtask below it. Refused beside `task`. */
                tree?: string | null;
                /** @description Filter by pull request id. */
                pull_request?: string | null;
                /**
                 * @description Filter by status. A named status also
                 *     lists sessions that have ended, as `all` does.
                 */
                status?: components["schemas"]["SessionStatus"] | null;
                /** @description Filter by seat. */
                seat?: components["schemas"]["Seat"] | null;
                /** @description Only sessions currently flagged as needing attention. */
                attention?: boolean | null;
                /**
                 * @description Only sessions whose directory is this absolute path, or a path under
                 *     it.
                 */
                dir?: string | null;
                /** @description Only sessions last active at or after this moment, RFC 3339. */
                since?: string | null;
                /** @description Only sessions last active at or before this moment, RFC 3339. */
                until?: string | null;
                /** @description Only sessions whose title contains this text, case-insensitive. */
                q?: string | null;
                /**
                 * @description List every session, whatever its age and whether it has ended, rather
                 *     than the live ones of the last 7 days.
                 */
                all?: boolean | null;
                /** @description Max sessions in the page (default 50, cap 200). */
                limit?: number | null;
                /** @description The `next_cursor` of the page before this one; opaque. */
                cursor?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SessionPageDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SessionDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_set_session_config: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetSessionConfigRequest"];
            };
        };
        responses: {
            /** @description The choice is on its way to the agent */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_cancel: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        /** @description omitted, or `subagent_id` omitted, cancels the session's own turn */
        requestBody?: {
            content: {
                "application/json": components["schemas"]["ConsoleCancelRequest"] | null;
            };
        };
        responses: {
            /** @description The turn, or the named subagent, was told to cancel */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_files: {
        parameters: {
            query?: {
                /** @description Text the path contains, case-insensitive. Empty matches every path. */
                query?: string;
            };
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ConsoleFilesDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description No agent runs for the session */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_input: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ConsoleInputRequest"];
            };
        };
        responses: {
            /** @description Permission answer or prompt accepted */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description An attachment cannot be sent */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_login: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ConsoleLoginRequest"];
            };
        };
        responses: {
            /** @description Login or retry accepted */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_queue_remove: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
                /** @description queued message id */
                message_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["QueuedMessageDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the message already went out */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_queue_move: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
                /** @description queued message id */
                message_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["MoveQueuedMessageRequest"];
            };
        };
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the message already went out */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_queue_send: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
                /** @description queued message id */
                message_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the message already went out */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_console_terminal: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description WebSocket. Client to server: JSON text frames, one `TerminalClientMessage` each — `resize` first, then `key`, `paste` and `mouse`. Server to client: binary frames of the terminal bytes that draw the full-screen console, and JSON text frames of `TerminalServerMessage`. */
            101: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_kill: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SessionDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_list_questions: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["QuestionDto"][];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_answer_question: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AnswerQuestionRequest"];
            };
        };
        responses: {
            /** @description The answer was sent to the agent */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_resume: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SessionDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_switch_session: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SwitchSessionRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SessionDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_trajectory_snapshot: {
        parameters: {
            query?: {
                /** @description A turn id: answer the whole turns older than it, newest last. */
                before?: string;
                /** @description How many turns to answer: 20 when omitted, at most 50. */
                limit?: number;
                /** @description A subagent id: each turn carries that subagent's steps alone. */
                subagent?: string;
            };
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TrajectorySnapshotDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the session streamed faster than its trajectory could be read, every time it was tried; ask again */
            503: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_trajectory_blob: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description session id */
                id: string;
                /** @description the stored event that holds the block */
                event_id: string;
                /** @description the place of the block in the event */
                index: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description the bytes of the block, with its MIME type */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/octet-stream": number[];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_trajectory_item: {
        parameters: {
            query?: {
                /** @description Add the call's raw input and raw output as `raw`. */
                raw?: boolean;
            };
            header?: never;
            path: {
                /** @description session id */
                id: string;
                /** @description the id of a `tool_call` step */
                item_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ToolCallDetailDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_trajectory_stream: {
        parameters: {
            query?: {
                /** @description How many turns the snapshot carries: 20 when omitted, at most 50. */
                limit?: number;
            };
            header?: never;
            path: {
                /** @description session id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description SSE stream of the trajectory (text/event-stream): a `snapshot` event (TrajectorySnapshotDto), then an `update` event per revision (TrajectoryUpdateDto). A client that falls behind gets a `resync` event (ResyncDto) and the connection closes. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "text/event-stream": components["schemas"]["TrajectoryUpdateDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    sessions_trajectory_steps: {
        parameters: {
            query?: {
                /** @description A step id: answer the steps older than it. */
                before?: string;
                /** @description How many steps to answer: 50 when omitted, at most 200. */
                limit?: number;
                /** @description A subagent id: page that subagent's steps in the turn. */
                subagent?: string;
            };
            header?: never;
            path: {
                /** @description session id */
                id: string;
                /** @description turn id */
                turn_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TrajectoryStepsDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    skills_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SkillDto"][];
                };
            };
        };
    };
    skills_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateSkillRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SkillDto"];
                };
            };
            /** @description name already exists */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    skills_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description skill name */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SkillDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    skills_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description skill name */
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateSkillRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SkillDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    skills_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description skill name */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    skills_reset_document: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description skill name */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SkillDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    hosts_digest: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SyncDigestDto"];
                };
            };
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_list: {
        parameters: {
            query?: {
                /** @description List tasks without a goal. */
                no_goal?: boolean;
                /**
                 * @description List the tasks of the goals that are planning or active, ended tasks
                 *     too, and each tree whose task with no goal and no parent is pending,
                 *     ready or in progress, with each subtask of it, ended ones too.
                 */
                live?: boolean;
                /** @description Filter by goal id. */
                goal?: string | null;
                /** @description List the tasks with no parent. */
                top?: boolean;
                /** @description List the subtasks of this task. */
                parent?: string | null;
                /** @description List this task and each subtask below it, at each depth. */
                tree?: string | null;
                /** @description Filter by status. */
                status?: components["schemas"]["TaskStatus"] | null;
                /**
                 * @description The task that runs this far task of another daemon (hosts), in whatever
                 *     goal and status: one task at most.
                 */
                origin_task_id?: string | null;
                /** @description Max tasks in the page (default 50, cap 200). */
                limit?: number | null;
                /** @description The `next_cursor` of the page before this one; opaque. */
                cursor?: string | null;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskPageDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_create_standalone: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateStandaloneTaskRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            /** @description invalid request, such as a base that is no branch name */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the named base branch cannot be looked up, made or pushed */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the task has not ended, a task that can still run depends on it, or its host cannot delete it */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateTaskRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_approve_step: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["ApproveStepRequest"] | null;
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the task waits for no approval, or step_gate_failed */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_cancel: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_diff: {
        parameters: {
            query?: {
                /**
                 * @description Give `git diff --stat`, the changed files and their line counts,
                 *     not the unified diff.
                 */
                stat?: boolean | null;
                /** @description Narrow the diff to this path, relative to the repository root. */
                path?: string | null;
            };
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "text/plain": string;
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    explanations_of_task: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ExplanationDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    explanations_start_of_task: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StartExplanationRequest"];
            };
        };
        responses: {
            /** @description a kept explanation of the same change, model and effort */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ExplanationDto"];
                };
            };
            /** @description the explainer started */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ExplanationDto"];
                };
            };
            /** @description an empty model, or a model or an effort the host or its agent cannot run */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description one runs already, there is no change, its range is not known, no worktree can be cut, or the agent does not start */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description a body with no model */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_file: {
        parameters: {
            query: {
                /** @description The file, relative to the repository root. Required. */
                path: string | null;
            };
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FileContentsDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_move_task: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["MoveTaskRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            /** @description an unknown host, or a model the host does not list */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the task cannot move, or the host is not eligible; code `move_pending` instead where the move waits for the old host's answer */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description a host did not answer */
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_post_to_session: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PostToSessionRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PostReceiptDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_open_pull_request: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["OpenPullRequestRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            /** @description not the current column's agent */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description the task is not in progress, has no forge or its integration is off, is not authenticated, or is not pushed */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_retry: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_send_step_back: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SendBackRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_complete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CompleteStepRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description step_gate_failed */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_fail: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FailStepRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_set_title: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetTitleRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_list_transitions: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskTransitionDto"][];
                };
            };
        };
    };
    tasks_transition: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["TransitionRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    tasks_tree: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description task id */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorktreeTreeDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            502: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    system_version: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Daemon version */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["VersionResponse"];
                };
            };
        };
    };
    workflows_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowDto"][];
                };
            };
        };
    };
    workflows_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateWorkflowRequest"];
            };
        };
        responses: {
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowDto"];
                };
            };
            /** @description name already exists, or the document is invalid */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    workflows_parse: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ParseWorkflowRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ParsedWorkflowDto"];
                };
            };
            /** @description workflow_invalid, with details.line */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    workflows_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description workflow name */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    workflows_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description workflow name */
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateWorkflowRequest"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    workflows_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description workflow name */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    workflows_reset: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description workflow name */
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowDto"];
                };
            };
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
}
