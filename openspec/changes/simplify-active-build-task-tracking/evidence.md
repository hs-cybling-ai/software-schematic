# Implementation evidence

Verified November 4, 2026.

## Delivered behavior

- One current project plan is shared by HTTP, MCP, the build command, and the screen. Claims select it atomically. Superseded, stale, and terminal plans are deleted; minimal version counters preserve revision continuity. Multiple roots are deferred.
- Compact upload-style queue rows show readable task names, scheduling switches, verified progress, completed strikethrough, and active phases. Technical IDs and evidence live in details; schematic navigation uses text links. Authored labels take precedence over architectural aliases; unnamed transitions use readable endpoints.
- Revision-bound activity distinguishes worker contact from actual phase updates. Each active step reports its own phase, activity, and timing. Heartbeats never imply completion. Missing reports and disconnected workers remain explicit.
- Independent steps may run concurrently within one focused work-item claim, up to four, with declared read/write boundaries. Overlapping writes, read/write conflicts, exclusive steps, invalid dependencies, and ambiguous parallel reports are rejected. The host coordinator must quiesce workers before checkpointing; declarations are not a filesystem sandbox.
- Verified step evidence, parent baselines, scope contracts, permissions, and finalization checks remain required. Skip requests wait for safe checkpoints and never count as completed work. Guidance persists with explicit acknowledgment. Restart revokes authority, resets interrupted steps, and preserves completed siblings and evidence.
- Managed build adapters require protocol 3.0, publish bounded readable steps before edits, report phases around long operations, reuse focused context, and permit safe host delegation. Ordinary replanning automatically advances the patch version instead of interrupting for a version choice. Explicit semantic overrides remain available.

## Automated verification

- Rust library: **156 passed** using `CARGO_INCREMENTAL=0 cargo test --manifest-path software-schematic-cli/Cargo.toml --lib --quiet`.
- MCP wrapper integration: **2 passed** using the corresponding `--test mcp_wrapper` command with local daemon networking enabled.
- Web: **151 passed across 12 files** using `npm --prefix software-schematic-web test -- --reporter=dot`.
- Web production build passed and regenerated bundled CLI assets; existing Vite large-chunk warning remains.
- Rust formatting, whitespace checks, and strict OpenSpec validation passed.
- Coverage includes canonical selection, singleton migration/deletion and version continuity, HTTP/MCP presentation equality, opaque-label rejection, phases versus contact timestamps, parallel boundaries/results/checkpoints/restart, evidence/finalization, guidance, skips, protocol upgrades, and managed custom-skill preservation.

Expected process/ONNX failure-fixture stderr does not indicate test failures.

## Mobile review

Reviewed the actual queue in browser frames at **320 and 390 CSS pixels**, including simultaneous Authoring and Testing steps, independent bars, switches, and completed strikethrough. Content width matched viewport width. Details and controls remained readable. DOM tests cover accessible labels, keyboard focus, drafts, and cursor preservation during refresh. Temporary preview files were removed.

## platform-cybling-ai deployment

Installed the rebuilt CLI, bundled UI, and managed adapter updates; preserved project-specific build guidance. The detached daemon is healthy and managed integrations are current. Hash verification confirmed **998 authored schematic files unchanged**.

Read-only inspection of the existing “Build a schematic plan” chat showed a stale claim followed by a version-choice interruption, with no business implementation edits. Refreshed that exact root, “Fund 1 SUI and create Cybling + fixed birth lien,” automatically to **1.0.2**. Exactly one current plan is ready and unclaimed. Live HTTP and MCP returned the same plan and readable task labels. No platform business build was started by this deployment.

The existing build chat must invoke `$build` again to reload the updated worker instructions and claim this plan. This verification does not establish a measured multi-hour production speedup.

## Schematic task naming correction — November 5

Worker-authored outcome titles previously replaced the visible schematic name. The queue now retains the authored parent name in each primary implementation/verification row, with narrower worker detail beneath it. New adapter instructions require exact node names and description-grounded summaries, including grouped names only within existing claim authority. Existing protocol-3 adapters upgrade through an exact prior fixture; custom platform guidance was preserved. The reported debt phrase traces to the named Message_DebtEvidence message flow and its generated contract, but the worker's paraphrase obscured that relationship.

Verification: **152 web tests passed**, **9 managed-adapter tests passed**, CLI and web production builds passed, strict OpenSpec validation and whitespace checks passed. A regression verifies that an unrelated worker verification title cannot hide Get Gas Object. Updated platform web assets and both adapter instructions, and atomically installed the rebuilt CLI **without restarting the daemon or altering claims/plans**. Refresh the browser to load the queue fix; existing cached worker instructions take effect on the next skill reload. No authored schematic or business implementation files were edited.

## Verified completion status progression — November 5

Both managed build skills now require `completionNodeStatuses` and rely on verified whole-node result acceptance to advance `new` → `modify` or `modify` → `locked` once. Server-derived durable receipts precede a narrow source-element status edit. Failed results, individual step completion, skipped work, open/locked nodes, and synthetic integration work do not create transitions. Replayed completion and integration cannot advance the same node twice. The runtime normalizes only its exact recorded completed status when checking the active plan, retaining all other scope-contract checks. Published-source hashes and dirty-browser deferral prevent overwriting newer or unsaved model edits. Pending receipt recovery runs on plan retrieval/listing/claims/completion. Finalization cannot delete unapplied receipts.

Clean browser tabs refresh status colors with selection and viewport retained. Dirty edits, including edits starting during fetch, prevent automatic import. Existing adapter upgrade fixtures preserve unmodified host updates; platform custom guidance is retained.

Validation: **162 Rust library tests**, **154 web tests**, and **2 MCP wrapper integration tests** passed; CLI/web production builds, formatting, whitespace and strict OpenSpec checks passed. Runtime coverage verifies both transitions, failure/no-change, duplicate-report rejection, active-scope continuity after root locking, dirty-document deferral, interrupted publication recovery, restart, synthetic integration/no-second-transition, and rejection after real model edits. Source edit tests cover exact target selection, unchanged sibling/layout content, inherited CMMN node overrides, and external-status conflict rejection. Browser tests verify refreshed colors/selection/viewport and protection of edits begun during fetch.

Updated platform-cybling-ai's runtime, UI and both skills after confirming no active worker; the idle daemon was restarted. All **60 authored BPMN/CMMN diagram hashes remained unchanged during deployment**. Status progression occurs on subsequent verified node completions, not by retroactively claiming old work succeeded.

A build invocation started after the idle deployment. It was left untouched. The final additive plan-retrieval retry improvement is installed in the binary for the next daemon start; the running daemon already supports the completion transitions and recovery through listing, claims, and completion. No second restart was performed.


## Chat-scoped saved plans — 2026-11-18

Implemented one active plan per chat session, with independent cross-chat claims and retained saved revisions. Build records/summaries and both creation transports carry stable `chat: {id, name}` metadata; legacy records default to Unassigned chat. Activating a plan suspends only its chat siblings in the same atomic graph snapshot, requests cooperative worker pause, and blocks replacement claims/finalization until safe checkpoint release. Completed/stale/suspended records retain their own approvals and test evidence. Root version uniqueness remains project-wide while unchanged-plan reuse is chat-local.

Resume validates the selected schematic scope and source snapshot at the safe suspension boundary. Changed source or a missing legacy snapshot marks the saved revision stale and requires replanning/fresh approvals and checks. Guidance/control updates on an already suspended revision cannot refresh its source snapshot. Hashing includes tracked and nonignored untracked file contents (with a non-Git fallback), excludes runtime/dependency/build directories, and leaves schematic authority to scoped graph validation. Symlinks are hashed without following their targets.

The Build screen offers named chats and a saved-plan selector scoped to the viewed chat. Switching either view only reads data; explicit Resume changes execution. Polling preserves chat/revision review and ignores late detail responses. Current chat names take precedence over historical titles, and duplicate display names keep separate IDs. Managed design/plan/build adapters supply stable conversation identity, filter build defaults by it, and upgrade from exact prior templates for both Codex and Claude without overwriting local customizations.

Validation:

- `cargo test --manifest-path software-schematic-cli/Cargo.toml -q`: 168 unit tests and 2 MCP wrapper integration tests passed. The sandbox initially blocked the integration daemon listener; the full suite passed with the required local-listener permission.
- `npm test --prefix software-schematic-web -- --reporter=dot`: 157 tests across 12 files passed.
- `npm run build --prefix software-schematic-web`: passed; packaged assets contain the Build chat and Saved plans controls. Existing large-chunk advisory remains.
- `openspec validate simplify-active-build-task-tracking --strict`: passed.
- `git diff --check`: passed.
- Chrome visual review with panels nominally sized 320, 390, and 640 px (content viewports 318, 388, and 638 px due to frame borders): no horizontal overflow in any panel. Selecting Memory service in the narrow panel displayed its plan while the other panels retained SDK integration. Unit tests verify view switching sends no execution control and that saved-plan Resume is explicit. The temporary preview fixture/server were removed/stopped.

Regression coverage includes simultaneous same-project chats, same-scope plans in different chats, same-chat safe suspension, stale revision/token rejection, finalization guards, restart and terminal-head migration without resurrection, revision-bound approval/evidence preservation, source-change and missing-snapshot rejection on resume, HTTP/MCP ownership and listing parity, adapter upgrades, and named chat/saved-plan controls. No other project was deployed or migrated; automatic worktree isolation remains outside this change. Existing hosts must reload updated managed skills to send their stable chat identity.
