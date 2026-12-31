---
id: issues-and-goals
status: current
updated: 2026-12-30
areas: [api, daemon, store, cli, ui, prompts]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/issues.rs
  - crates/ariadne-daemon/tests/it/prompts.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-cli/src/commands/goal.rs
  - crates/ariadne-cli/src/commands/issue.rs
  - crates/ariadne-cli/src/cli/tests.rs
  - ui/src/features/issues/issues-page.test.tsx
  - ui/src/features/new/last-choices.test.tsx
  - ui/src/features/forge/forge-tables.browser.test.tsx
  - ui/src/features/forge/forge-hosts.test.tsx
  - crates/ariadne-daemon/tests/it/pull_requests.rs
  - ui/src/events/dispatch.test.ts
---

# Issues and goals

## Scope

In: reading issues from enabled forge repositories and creating a goal from one.
Out: forge detection and enablement (025), goal planning (003), and the landing procedure.
The CLI and desktop conventions are in 014 and 015.

## Behavior

1. `GET /v1/repositories/{id}/issues` reads open issues from the forge each time. `assigned=me` is the default and filters by the stored forge login. `assigned=all` reads all open issues. No issue is stored locally.
2. `GET /v1/repositories/{id}/issues/{number}` reads one issue. Both routes refuse a repository whose forge integration is off with 409.
3. Each issue has its number, title, body, URL, labels, assignees, and update time. It is read through `gh api` on the integration's own host, every page of them, a hundred a page: `gh api --paginate repos/<owner>/<name>/issues?state=open` (with `assignee`), leaving out the pull requests that endpoint lists too. One issue is `.../issues/<number>`. The CLI's own `issue list` reads one page and, without a host, the default one.
4. A goal can store a nullable `issue_url`. Its DTO carries the URL. An orchestrator briefing for such a goal names the issue and requires every author request body to say `Closes <url>`.
5. `ariadne issue ls --repo <id|path> [--all]` reads the issue list. `ariadne goal create --from-issue <url> --model ...` reads the issue detail and uses its title and body when `--title` and `-d` are absent. `ariadne goal inspect` prints the issue URL.
6. The Issues tab of the Forge screen, at `#/forge/issues`, lists issues from enabled repositories. It filters by repository and has an Assigned to me toggle on by default, both kept in the URL. The toggle is one button with its text inside, at the height of the other filters. A row reads in one order: Issue, Labels, Assignees, Updated, then the shared row menu (015 rule 138), which offers Create goal.
   - Issue shows the title, a link to the issue named by its number and title. Under it, one muted line shows the number, the repository and, by 015 rule 74, the dot of each host that lists it. The hint and the accessible name of each dot give the host.
   - Labels shows one tag icon, then the label names as plain muted text with a middle dot between two names. A label has no border, no fill and no colour. Assignees shows the logins after an icon. It breaks between two logins first, and inside a login only where the login is longer than the cell. Updated shows the update age, right-aligned. A row with no label or no assignee leaves that cell empty.
   - The table has the look of the Pull requests table (026): one heading cell, one cell inset, one title style over a line of facts, and an empty state with an icon. It shows no pill.
   - Below 60rem of table, a row folds into lines: the issue across the row, then the labels, then the assignees with the age and row menu at the end of the line. A row with no label takes no line for it. Down to the 33.9rem the Forge screen has beside a pinned pane (015 rule 2), nothing scrolls sideways and no cell leaves its row.
7. Each repository fetch (026 rule 6) reads the open issues too, and publishes `issues_changed` with the repository id where they moved since that fetch worker's last read (012). A webhook delivery of an issue event wakes that fetch (027). The desktop reads that repository's issue lists again on the event, both assignment filters; the issues of other repositories stay.
8. A text box narrows the Issues tab to the words of the number, title, body, labels or assignees, kept in the URL. `issues_changed` reads them again on its own. Refresh, offered only while a repository in view polls or its webhook is down (026), reads the issues from the forge again.
9. Create goal in an issue’s row menu opens the New dialog on Goal (015 rules 146 and 148) with the issue's body, repository and host. The description ends with a blank line and `Issue: <url>`. The dialog shows no title field; the create sends the issue's title and URL. The model and its effort come from the choices of the last goal, where the host of the issue has them. The goal panel links to the issue.

## Acceptance criteria

- The live route reads every page of an enterprise host's issues through `gh api --hostname`, leaves out a pull request, passes the login for `me`, and refuses an integration that is off (`issues.rs::open_issues_are_live_on_every_page_of_the_integrations_host`).
- A goal stores and returns `issue_url`, and its orchestrator briefing names the issue and `Closes` line (`prompts.rs::an_issue_goal_keeps_its_url_and_briefs_the_orchestrator_to_close_it`).
- The CLI creates a goal using the issue title and body (`goal.rs::create_from_issue_reads_its_title_and_body_through_the_route`).
- The CLI issue list selects the repository and assignment filter (`issue.rs::issue_ls_uses_the_repository_and_assignment_filter`).
- The CLI accepts issue creation and issue listing flags (`cli/tests.rs::an_issue_can_supply_the_goal_title_and_repository`).
- The Issues screen lists an issue with its facts in the order of rule 6 and opens a filled goal dialog (`issues-page.test.tsx::lists forge issues with their facts and fills the goal dialog from a chosen issue`).
- The labels are plain muted text after one tag icon, and an issue with no label has an empty cell (`issues-page.test.tsx::shows the labels as plain muted text after one tag icon, and an empty cell with no label`).
- Each host of an issue is a dot, with the host in its hint and its accessible name (`forge-hosts.test.tsx::merges the issues of every host, and names the host of each`).
- A goal from an issue takes only the model from the saved choices and sends the issue's title and URL (`last-choices.test.tsx::fills a goal from an issue, with the saved model alone, and sends its title and URL`, `::leaves the model of an issue's goal empty where its host does not have the saved one`).
- In Chromium and WebKit, a wide issue row lays its columns left to right in that order with nothing scrolled and every part inside its cell, and at the narrowest Forge width, in the light and the dark theme, it folds into its lines with no cell outside its row, a login with no break in it included; the keyboard meets its controls in the order it reads (`forge-tables.browser.test.tsx::lays a wide issue row in one order of columns, with nothing scrolled`, `::folds each issue row at the narrowest Forge width, in the light theme, with nothing scrolled or cut`, `::folds each issue row at the narrowest Forge width, in the dark theme, with nothing scrolled or cut`).
- Both Forge tables share one type scale, one inset and one title style (`forge-tables.browser.test.tsx::draws both tables in one type scale, one inset and one title style`).
- It asks for the issues assigned to me first, and for every open one once the toggle is off, and Refresh reads them again (`issues-page.test.tsx::asks for issues assigned to me first, and for every open one once the toggle is off`).
- It narrows the issues by text (`issues-page.test.tsx::narrows the issues to the words of their title or description`).
- A fetch publishes `issues_changed` only when the open issues moved (`pull_requests.rs::a_fetch_publishes_issues_changed_only_when_the_open_issues_moved`).
- The event refetches both assignment filters of that repository and no other (`dispatch.test.ts::issue events > refetches both assignment filters of the repository whose issues moved, and no other`).

## Sources

`crates/ariadne-daemon/src/forge/`, `crates/ariadne-daemon/src/http/issues.rs`,
`crates/ariadne-api/src/issues.rs`, `crates/ariadne-store/migrations/0001_init.sql`,
`crates/ariadne-cli/src/commands/issue.rs`, `crates/ariadne-daemon/src/forge/poll.rs`,
`ui/src/features/issues/issues-page.tsx`, `ui/src/features/new/`, `ui/src/features/forge/forge-table.tsx`,
`ui/src/events/dispatch.ts`.
