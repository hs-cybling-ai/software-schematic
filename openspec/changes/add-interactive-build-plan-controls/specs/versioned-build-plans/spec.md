## MODIFIED Requirements

### Requirement: Durable plan, progress, and evidence records
The runtime SHALL persist each immutable build plan in the project graph database and SHALL keep mutable progress, controls, questions, execution events, and verification evidence separate from the immutable plan. The graph SHALL be authoritative; `.ss/workflows/builds/<plan-id>/` files SHALL serve only as legacy migration inputs or compatibility exports. Workflow updates SHALL preserve schematic scope-contract identity, and schematic graph refresh SHALL preserve workflow records and stable task-to-entity links. Valid existing file-backed plans SHALL migrate idempotently without changing plan IDs, semantic versions, scope contracts, or recorded evidence. Failed or conflicting migration SHALL return an actionable error and SHALL NOT silently discard plans or fall back to a stale writable copy. A plan SHALL contain project identity, selected scope, semantic version, source-manifest and graph revisions, ordered work items, context references, dependency relationships, and declared implementation-contract outputs, but SHALL NOT contain credentials, chat transcripts, copied requirement corpora, or executable scripts.

#### Scenario: Host changes after Play
- **WHEN** Play creates a plan and the developer later invokes the build skill from Codex or Claude
- **THEN** the selected host can recover the same validated plan, progress, and prior evidence from the project runtime

#### Scenario: Plan content is inspected
- **WHEN** a developer inspects the persisted plan
- **THEN** the record is declarative, bounded, non-sensitive, and contains no generated shell, Python, Codex, or Claude executable payload

#### Scenario: Legacy plan migration is retried
- **WHEN** a valid file-backed plan is imported again after an interrupted migration
- **THEN** the graph contains exactly one equivalent plan with its existing evidence and execution state

#### Scenario: Schematic graph refresh occurs during execution
- **WHEN** the runtime republishes the schematic graph while a plan has progress, controls, questions, and events
- **THEN** workflow records remain durable and unrelated schematic edits do not invalidate the captured scope contract

#### Scenario: Graph persistence fails
- **WHEN** a plan mutation cannot commit to the graph
- **THEN** the runtime reports failure without acknowledging an unpersisted control or writing an alternate authoritative file
