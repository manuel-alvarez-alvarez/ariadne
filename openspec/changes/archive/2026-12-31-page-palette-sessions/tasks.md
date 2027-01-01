## 1. The palette read

- [x] 1.1 Read one page of the newest sessions from each host; verify with `sessions.test.tsx` "reads one page of the newest sessions from each host before any text"
- [x] 1.2 Search each host after a pause, one page; verify with `sessions.test.tsx` "searches each host once for the text, after a pause in the typing"
- [x] 1.3 Say that the search runs; verify with `sessions.test.tsx` "says that it searches until the hosts answer the text"
- [x] 1.4 Keep the other fields on the newest page; verify with `sessions.test.tsx` "matches a newest session by its other fields too, in any order of words"
- [x] 1.5 Read no session while closed; verify with `sessions.test.tsx` "reads no session while it is closed, over an open task too"
- [x] 1.6 Show a session of both reads one time; verify with `sessions.test.tsx` "shows a session one time when both reads return it"
- [x] 1.7 List a match by title, drop the matches of an earlier text, and match the first page alone; verify with `sessions.test.tsx` "lists a match of the daemon whose row names its task or its goal", "drops the matches of an earlier text while the new one waits" and "matches by the other fields the first page alone of a list that holds more"
- [x] 1.8 State the read in `ui/AGENTS.md`; verify that each symbol it names exists
