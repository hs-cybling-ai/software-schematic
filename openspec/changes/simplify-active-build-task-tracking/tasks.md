## 1. Persist readable execution steps

- [x] 1.1 Add backward-compatible step definitions, step results, activity, and guidance records to the build protocol; verify JSON/schema round trips and legacy fixture loading.
- [x] 1.2 Persist execution breakdown revisions separately from immutable scope in filesystem and workflow graph storage; verify restart recovery preserves identifiers, accepted criteria, and prior evidence.
- [x] 1.3 Add revision-checked breakdown publication/refinement with parent, dependency, scope, and claim validation; verify stale claims, cycles, and out-of-scope refinements are rejected.
- [x] 1.4 Implement step start/result transitions and evidence validation under the parent claim; verify partial step completion survives restart and cannot prematurely complete its parent.
- [x] 1.5 Expose integration checks and contract publication as finalization steps with validated execution authority; verify unfinished finalization prevents plan completion and failed checks remain visible.

## 2. Connect activity and user direction

- [x] 2.1 Extend HTTP/MCP capabilities and schemas with step reporting and adapter protocol negotiation; verify unsupported adapters receive actionable upgrade errors before claiming step-enabled work.
- [x] 2.2 Add bounded factual activity updates and current-step timing to revisioned events; verify heartbeat-only updates never change completion and sensitive/full tool output is excluded.
- [x] 2.3 Add persisted task/step guidance requests and exact-revision worker acknowledgment; verify restart recovery, stale submission conflicts, and scope/permission rejection outcomes.
- [x] 2.4 Add explicit step Skip/Restore behavior and retain whole-item setEnabled controls; verify active skips await safe checkpoints, preserve evidence, and block required dependents without counting as complete.

## 3. Update managed delivery adapters

- [x] 3.1 Update shared Play/conversational preparation to publish readable outcome-based steps before source implementation; verify both paths produce equivalent preparation behavior for the same scope.
- [x] 3.2 Update Codex and Claude managed build instructions to start/report/verify steps, report factual long-call activity, and acknowledge guidance and skips; verify generated skill fixtures cover both hosts and protocol requirements.
- [x] 3.3 Add concrete task-writing examples and safe refinement rules to the managed workflow; verify examples split a broad schematic item into bounded implementation and verification outcomes without adding scope.
- [x] 3.4 Add legacy resume handling that prepares only remaining work at a safe checkpoint; verify completed historical evidence is retained without invented step history.

## 4. Show the active build clearly

- [x] 4.1 Extend plan summaries with authoritative execution/contact data; verify live, paused, waiting, disconnected, and multiple-active fixtures support selection without fetching every plan.
- [x] 4.2 Make polling and selection follow the canonical live plan; verify worker claims win over remembered browser selection, late responses are ignored, and retired plans do not reappear.
- [x] 4.3 Replace the default dropdown with labeled scope/version/state and a single current-root queue; verify no-live-plan and disconnected states are explicit.

## 5. Replace the panel with a simple checklist

- [x] 5.1 Render one ordered step list with read-only completion indicators, a single count, and compact current activity; verify enabled pending tasks are unchecked and finalization remains visible.
- [x] 5.2 Replace schematic navigation buttons with secondary semantic text links; verify exact nested-target navigation, missing-target behavior, and independent keyboard operation.
- [x] 5.3 Move scope, evidence, dependencies, permissions, and timeline behind task details; verify the default view has no repeated group cards or pills and keeps per-task progress compact.
- [x] 5.4 Add clear Skip/Restore and Guide task controls with pending/acknowledged/rejected outcomes; verify drafts survive polling and pause, questions, answers, and MVP controls still work.
- [x] 5.5 Implement responsive wrapping, accessible states, stable focus, and non-disruptive refresh; verify keyboard use, screen-reader labels, and no horizontal scrolling at 320 and 390 CSS pixels.

## 6. Verify the full user workflow

- [x] 6.1 Exercise a multi-step build through preparation, implementation, verification, finalization, and completion; verify only evidenced outcomes become checked and the current task matches the worker.
- [x] 6.2 Exercise long-running work, disconnect/reconnect, runtime restart, skip/restore, guidance, conflicting clients, and plan replacement during an active run; record observable results and fix status inconsistencies.
- [x] 6.3 Run relevant Rust protocol/runtime/MCP and web panel tests plus a mobile viewport review; record commands and results in change evidence before marking implementation complete.

## 7. Keep only live plans per root

- [x] 7.1 Persist minimal version counters with the workflow graph and delete superseded/terminal plans; verify same-root replacement, single-root enforcement, retired claims, migration, and restart/version continuity tests.
- [x] 7.2 Remove historical navigation and show one current root plan; verify ready/paused states remain visible and obsolete versions never reappear.
- [x] 7.3 Rebuild and update platform-cybling-ai, migrate its stored plans, and verify the live list contains at most one plan per root with authored schematic hashes unchanged.

## 8. Keep the worker and screen synchronized

- [x] 8.1 Persist one shared current-plan selection, set it atomically with claims, and make UI and build defaults consume it; verify cross-root selection and restart tests.
- [x] 8.2 Resolve unnamed transitions from named endpoints, hide technical IDs in details, and reject opaque new task labels; verify the Sui_P2 case.
- [x] 8.3 Persist explicit worker phases and separate activity timestamps from heartbeat contact; verify current task/phase rendering, missing reports, and protocol upgrades.
- [x] 8.4 Replace the panel rows with a tight upload-style queue using verification bars, scheduling switches, completed strikethrough, and active phase sections; verify controls and mobile layout.

- [x] 8.5 Support independent concurrent steps within the single focused work-item claim, with per-step phases and declared disjoint write boundaries; verify overlapping/exclusive-step rejection, independent reports/results, safe checkpoint release, restart recovery, and multiple queue bars.

- [x] 8.6 Remove the routine semantic-version interruption, refresh the exact stale root selected in the existing platform build chat, and verify one live plan is shared by HTTP and MCP without starting implementation or modifying authored schematics.

## 9. Ground task names in the schematic

- [x] 9.1 Keep authored schematic names visible above worker detail, require source-grounded adapter labels and grouped summaries, preserve legacy adapter upgrades, and verify queue regression coverage.

## 10. Reflect verified completion in diagram status

- [x] 10.1 Advance completed nodes once from new to modify or modify to locked, persist recoverable receipts, preserve active plan authority, update host skills, and verify failure/partial/retry/restart and browser refresh behavior.

## 11. Save plans and scope execution to chat sessions

- [x] 11.1 Persist backward-compatible chat ownership and suspension, retain all revisions/evidence, and atomically select one active plan per chat.
- [x] 11.2 Allow separate chats to claim independently; suspend same-chat predecessors cooperatively and block replacement claims/finalization until safe release.
- [x] 11.3 Revalidate selected spec and source on resume; preserve stale approvals/evidence on the original revision and require replanning when changed.
- [x] 11.4 Add named chat and saved-plan selectors; preserve viewed chat/review across polling and keep viewing independent of execution.
- [x] 11.5 Update capabilities, HTTP/MCP ownership, managed adapter upgrade fixtures, and documentation; verify runtime, transport, UI, migration, and bundled assets.
