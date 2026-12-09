## 1. Shared policy and graph eligibility

- [x] 1.1 Introduce shared automatic/ask/block classification preserving canonical `locked` and defaulting absent/unrecognized status to ask; verify classification tests cover all statuses and fallback values.
- [x] 1.2 Update natural-language discovery, explicit root validation, and implementation-context eligibility to distinguish conditional open candidates from automatic targets and locked context; verify unique open matches, ambiguity, locked-only matches, and stale revisions.
- [x] 1.3 Update selected-boundary derivation to include conditional open work without expanding containment/composition traversal; verify Play and conversational planning produce equivalent scopes including mixed-status nested and shared compositions.

## 2. Permission records and execution guards

- [x] 2.1 Extend immutable plan metadata and mutable progress with conditional work and bounded permission requests/decisions keyed to project, plan, item, scope contract, and proposed changes; verify serialization round trips and absent legacy fields grant no permission.
- [x] 2.2 Expose permission state and decision recording through runtime/MCP tools, retaining read-only context before approval; verify no mutation authority is granted by selection, Play, generic build requests, missing decisions, denial, or stale approvals.
- [x] 2.3 Enforce matching permission at open modification authorization, generated-contract publication, result acceptance, and final completion; verify locked effects are rejected even with an approval record and scope/revision checks still apply.
- [x] 2.4 Support waiting/denied conditional items without completing them or starving independent automatic work; verify sequential claims, dependency blocking, interruption/resume, approval reuse, and renewed requests when proposed changes expand.

## 3. Skills and user guidance

- [x] 3.1 Update generated plan/build instructions for both Codex and Claude to describe automatic/ask/block behavior and require explicit permission before all proposed open modifications, including supporting effects; verify generated adapters contain consistent guidance and planning performs no implementation.
- [x] 3.2 Update managed project instructions, MCP descriptions, and delivery/MCP documentation to remove conflicting open-context-only rules; verify a targeted search finds no active contradictory guidance.
- [x] 3.3 Update editor status explanations and accessible text for open permission semantics while preserving status values, colors, persistence, and manual editing; verify relevant editor status tests.
- [x] 3.4 Retain recognition of prior managed adapter versions during update/repair and preserve customized adapters; verify installation and repair tests for both supported hosts.

## 4. Integration verification

- [x] 4.1 Exercise a mixed-status build through planning, automatic new/modify execution, open permission approval/denial, locked rejection, contract publication, and final completion; verify no protected effects occur before matching authority and independent work can proceed.
- [x] 4.2 Run relevant CLI and web checks and validate this OpenSpec change; record commands and results confirming revision invalidation, legacy-plan behavior, selected-boundary constraints, and host parity.
