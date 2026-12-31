# Rules of forge-integration

Each row maps a rule of `specs/025-forge-integration.md` to the requirements of
`openspec/specs/forge-integration/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| Introduction | Manual start of each review<br>Forge CLI only<br>GitHub alone in this release<br>Closed set of forge kinds |
| 1 | One forge row for a repository<br>Fields of the forge row<br>No pin on the forge row<br>Lower case of the forge names<br>No row with no usable remote<br>Row deleted with its repository<br>Hook metadata of the row<br>Manual start of each review |
| 1a | Forge kind allowed by the database<br>Narrowing of the first migration |
| 2 | Choice of the remote |
| 3 | URL that the daemon reads<br>URL forms<br>Owner and name of a path<br>No forge for a local URL |
| 4 | Forge of a host |
| 5 | Times of the detection<br>Writes of a detection<br>Remote of another forge repository |
| 6 | Event of a row write |
| 7 | Forge field of a repository<br>Forge of a goal's repositories |
| 8 | Forge field of a repository write<br>Absent forge field<br>Unknown forge field<br>Forge change with no row<br>Refused forge write<br>One transaction for both writes<br>One event after the commit |
| 9 | Sign-in check on an enable<br>Stored login<br>Disable clears the login<br>One row enabled for a forge repository<br>Message of the refused second enable<br>Check before the sign-in probe<br>Check inside the transaction |
| 10 | gh_bin key<br>Value of gh_bin<br>Run of the forge CLI |
| 11 | Layout of the forge client<br>Addition of a later forge |
| 12 | Forge detection route<br>Path of the detection route |
| 13 | Forge flag of the repo commands<br>No review pin flags<br>No forge flag<br>Manual start of each review |
| 14 | FORGE column of the repository list<br>Forge block of a repository |
| 15 | Columns of the repositories table<br>Repository column<br>Forge column<br>Setup column<br>Hosts column and pills |
| 16 | Forge switch of a registered repository<br>Forge switch of a new repository<br>Times of the path probe<br>No forge switch<br>Forge field of an edit<br>Forge field of a registration<br>Refused enable in the dialog<br>Reset of the switch on a new answer<br>Switch kept on the same answer |
