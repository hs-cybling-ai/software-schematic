# Scoped build and existing-diagram reconnect rollout

## Behavior

- `control_live_session` `execute` and `claim` accept an optional `taskId` or `scopeRef` (never both). An omitted selector retains the existing whole-session behavior.
- A scoped execution request is persisted on the live session, so native workers use the same selection. A non-runnable selection returns a concrete blocker without claiming unrelated work.
- `edit_live_design` supports `reconnectBpmnProcess`. It takes a reachable CMMN `anchorRef`, the existing canonical `diagramPath`, and `expectedProcessName`. Preview returns revisions for both the link document and untouched BPMN target; apply revision-checks both, writes only the CMMN link, republishes, and verifies that the target is live-reachable.
- Graph readback continues to report every discovered unreachable diagram with `diagram is not reachable from root`; reconnect apply additionally fails if the requested target remains unreachable.

## Focused verification

From the repository root:

```sh
cargo test --manifest-path software-schematic-cli/Cargo.toml scoped_execution_skips_earlier_ready_work_and_reports_precise_blockers -- --nocapture
cargo test --manifest-path software-schematic-cli/Cargo.toml reconnects_an_existing_orphan_without_rewriting_its_identity_or_history -- --nocapture
npm test --prefix software-schematic-web
cargo fmt --manifest-path software-schematic-cli/Cargo.toml --check
```

The reconnect regression uses a temporary project and checks stale revision, wrong target, cycle, duplicate/repeat safety, preserved BPMN/node IDs, preserved attached Markdown, and published reachability. The scoped execution regression covers unrelated earlier ready work, a selected task, a blocked dependency, duplicate/stale claims, and pause/resume while retaining task and attempt history.

## Rollout boundary

Build and package through the normal release workflow after review. Do not replace an active project's SSW binary, restart its daemon, or use reconnect against a live project as part of this verification. A project is not unblocked until its own model is separately backed up, upgraded, reconnected through preview/apply, and read back as reachable.
