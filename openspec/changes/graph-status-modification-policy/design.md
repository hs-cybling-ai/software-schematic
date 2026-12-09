## Context

See proposal.md for motivation. Current skill templates, managed instructions, graph scope resolution, and runtime plan derivation all encode new/modify-only eligibility. A template-only change would still reject open targets. Status is persisted as `locked`, not `lock`. Plans are immutable; progress and claim evidence are mutable and revision checked.

## Goals / Non-Goals

**Goals:** Make the three behaviors consistent across both hosts, graph resolution, selected-boundary plans, resumed builds, and status help text. Preserve sequential claims and existing scope containment.

**Non-Goals:** Rename persisted statuses, change status colors, restrict direct manual editor actions, alter the design proposal approval flow, expand graph traversal, or authorize unrelated features.

## Decisions

1. Centralize classification as automatic (`new`, `modify`), ask (`open` and default/unrecognized), or block (`locked`). Keep discoverability distinct from mutation authority. Excluding open entirely prevents the requested workflow; treating all unlocked entities as authorized bypasses consent.
2. Represent reachable open work conditionally in plans using the same scope derivation as Play. Show status and permission requirement during planning. Do not solicit implementation approval simply to inspect or create a plan; the build asks once it can explain the concrete proposed modification. Selection and version choices are separate decisions.
3. Store bounded permission requests/decisions in mutable runtime progress, keyed to project, plan, item, scope-contract revision, and proposed change scope. Expose request/decision state through plan tools. A claimed open item may provide read-only context for preparing the request; mutation authority remains withheld until explicit user approval is recorded. The adapter must collect a real user decision, never invent one. The runtime validates recorded authority at context authorization, contract publication, and result acceptance. These tools cannot sandbox arbitrary host filesystem writes; generated agent guidance must enforce the same policy before every write.
4. Permission covers the specifically described set of modifications. Multiple edits realizing the same approved changes do not require repeated prompts; additional changes outside that description do. Persist evidence so an interruption does not erase or broaden consent. Denied or pending changes stay incomplete; independent ready work may proceed without declaring blocked dependencies complete. Extend progress states/queue eligibility as needed to avoid retry loops or starving independent automatic items.
5. Check affected behavior as well as the focused item's status. Supporting edits and generated contracts cannot bypass open permission or locked protection. A locked dependency blocks the proposed effect; report it for manual design correction. Approval never changes status or expands the selected graph boundary.
6. Update current Codex/Claude templates, managed project guidance, documentation, and editor explanations together. Preserve recognized prior template fingerprints for repair/update; retain locally customized adapters with diagnostics. Older plans carry no implied permission and must be replanned if their manifest lacks needed conditional work.

## Risks / Trade-offs

- Broad approvals could authorize unintended behavior → Bind decisions to named items and concrete changes; ask again when scope expands.
- Runtime guards cannot observe every filesystem write → Require a pre-edit affected-item check in both adapters and test the protocol guards and generated instructions.
- Queue pauses could prevent useful automatic work → Skip waiting/denied items only where dependencies permit, preserving one active claim.
- Old text could contradict the new policy → Search templates, MCP instructions, managed guidance, status labels, documentation, and tests for the former context-only rule.

## Migration Plan

Add protocol fields and default absent permission to unapproved; update runtime classification and conditional queue handling; regenerate supported adapters and managed guidance through normal update/repair. Preserve customized files. Validate both hosts and Play/conversational parity. Rollback restores the prior stricter policy and stops conditional open work; stored approvals alone never authorize a legacy runtime to execute new work.
