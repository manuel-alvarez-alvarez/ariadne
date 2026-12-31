# Rules of ai-gateways

Each row maps a rule of `specs/042-ai-gateways.md` to the requirements of
`openspec/specs/ai-gateways/spec.md` that hold it. The main requirement of the
rule comes first. A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| 1 | Fields of a gateway record |
| 2 | List of the gateways<br>Read of one gateway |
| 3 | Create of a gateway<br>Answer of a create<br>Create with a name that exists |
| 4 | Replace of a gateway<br>Answer of a replace<br>Coding models through a replace |
| 5 | Delete of a gateway |
| 6 | Unknown gateway name |
| 7 | Name of a gateway |
| 8 | Base URL of a gateway<br>Trailing slash of a base URL |
| 9 | Bad field of a gateway<br>Key that a header cannot carry |
| 10 | Gateway events<br>Gateways in OpenAPI |
| 11 | No key in an answer or event<br>api_key_set of a gateway<br>Key that a gateway repeats |
| 12 | Update with no key<br>Update with an empty key |
| 13 | Read of the models of a gateway<br>Authorization of a model read |
| 14 | Answer of a model read<br>model_type of a model<br>decision mark of a model<br>details of a model |
| 15 | Unreachable gateway<br>Reason of an unreachable gateway<br>Redirect of a model read |
| 16 | Time limit of a model read |
| 17 | Digest item of a gateway |
| 18 | ai-gateway commands |
| 19 | Output of ai-gateway ls<br>Output of ai-gateway models |
| 20 | Changes of ai-gateway edit<br>Flag of ai-gateway edit<br>Edit of an unknown gateway |
| 21 | Local-only gateway writes |
| 22 | Desktop patch of an updated gateway<br>Desktop reads after an updated gateway<br>Desktop drop of a deleted gateway<br>Desktop reads after a deleted gateway<br>Catalog read after a gateway write |
| 23 | AI Gateways page<br>Gateway writes of the page<br>No key on the page<br>Header of a gateway section<br>Coding pill always shows<br>Default pill<br>Name and hint of a header pill<br>Live header pills<br>Place of the models table<br>Count of a silent gateway<br>Reason of a silent gateway<br>Section of a failed model read<br>Open section at the start<br>Folding of a section<br>State of a section chevron<br>Header of a folded section<br>Model read on each opening<br>Edit and Remove of a section<br>Focus after a dialog<br>Focus after a control goes away<br>Empty state of the page<br>Loading state of the page<br>Failed read of the gateways<br>Failed later read of the gateways<br>Error of the default decision model<br>Wrap on a narrow screen<br>Long default model ID<br>Hint of a cut model ID<br>No sideways scroll of the page<br>Folded models table |
| 24 | Refusal at a field<br>Name through an edit<br>Edit with no change<br>Base URL of an edit<br>Key of an edit |
| 25 | Columns of the models table<br>Context window of a model<br>Owner of a model<br>Missing fact of a model<br>Model cell<br>Type pill<br>Hint of a Chat pill<br>Pills of Ariadne use<br>Values of the coding pill<br>Values of the default pill<br>Tint of a selected value<br>Muted value<br>Icons of the use values<br>Skeleton of a loading default<br>Name and hint of a use pill |
| 26 | Side panel of a model<br>Independent default action<br>Fields of the side panel<br>Other fields of the panel<br>Field with no value<br>Escape of the side panel<br>Focus after the side panel |
| 25a | Chat model<br>Coding control of a chat model<br>Write of the coding control<br>Stale ids in a coding write<br>Refused coding write |
| 25b | Coding model in the table<br>Coding model in the side panel<br>Live coding marks |
| 25c | Wide models table<br>Folded models table<br>Tab stops of a folded row<br>No sideways scroll of the table |
| 27 | Default decision model pair<br>Pair through a gateway deletion |
| 28 | Read of the default decision model<br>Write of the default decision model<br>Clear of the default decision model |
| 29 | Requirements of a default<br>Refused default<br>Failed model listing of a default |
| 30 | decision_model_updated event |
| 31 | ai-gateway default command<br>Clear of the default on the CLI<br>Show of the default on the CLI<br>Local-only default writes |
| 32 | Default mark on the CLI<br>Desktop controls of the default |
| 33 | Coding models of a gateway<br>Empty default of the coding models<br>coding_models of AiGatewayDto |
| 34 | Write of the coding models<br>Answer of a coding write<br>Event of a coding write |
| 35 | New coding model check<br>Silent gateway at a coding write<br>Removal without a gateway read |
| 36 | Synced write of the coding models<br>Sender of a synced write |
| 37 | ai-gateway coding commands<br>Output of the coding commands<br>Removal of a model not in the list<br>Local-only coding commands |
| 38 | Catalog row of a coding model<br>Gateway reads of the catalog<br>Catalog after an added coding model<br>Catalog rows after another coding write<br>Gateway read of a host after a push<br>Silent gateway in the catalog<br>Refresh with a silent gateway |
| 39 | Pin on a gateway<br>Coding model of a pin |
| 40 | Environment of a gateway session<br>No model option on a gateway session<br>Session on the agent's own model |
| 41 | Model list before a launch<br>Failed gateway launch |
| 42 | Switch of a gateway model<br>Gateway read before the old agent stops |
| 43 | Key in the agent environment<br>Key in the outputs of a gateway session<br>Cleaned permission request<br>Match of a cleaned choice<br>Cleaned text for the decision model |
