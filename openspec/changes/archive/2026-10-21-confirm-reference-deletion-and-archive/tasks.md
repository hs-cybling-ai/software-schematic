## 1. Reproduce and resolve ownership

- [x] 1.1 Add regression fixtures reproducing deleted CMMN package-link recreation on startup and exercise BPMN reference deletion with two callers; verify the fixtures distinguish synthesis from stale autosave or graph refresh.
- [x] 1.2 Implement canonical removal-set and file-ownership resolution across BPMN and CMMN; verify short/qualified Names, inline subprocesses, missing targets, container selection, duplicate references, cycles, mixed folders, and shared documentation with focused tests.
- [x] 1.3 Implement server deletion preview with fresh project-wide remaining-caller checks and source-manifest revisions; verify adding a caller or changing a file invalidates the preview.

## 2. Durable archival and recovery

- [x] 2.1 Add archive manifests, payload preservation, and phase journaling outside schematics; verify original bytes, paths, checksums, root protection, confinement, and exclusion from diagram/graph enumeration.
- [x] 2.2 Implement idempotent coordinated deletion/archival commits under revision checks; verify shared targets and independent descendants survive and duplicate requests create exactly one archive.
- [x] 2.3 Implement rollback/startup reconciliation and conditional archive restore; verify injected failures at each phase and restore collisions preserve both prior and newer content.
- [x] 2.4 Publish committed changes to graph refresh and dependent build-plan invalidation; verify archived objects disappear from active discovery while retained shared targets remain usable.

## 3. Persist intentional discovery removal

- [x] 3.1 Add empty-default, revisioned source/target suppression persistence and consult it during startup package-link synthesis; verify reference-only deletion survives restart without hiding other callers or newly discovered packages.
- [x] 3.2 Provide explicit navigation to retained diagrams and Show package link restoration; verify clearing one suppression restores exactly one link and leaves other suppressions unchanged.

## 4. Editor confirmation and history

- [x] 4.1 Route keyboard, context-pad, and multi-selection/container reference deletion through one pre-mutation confirmation; verify Cancel changes nothing and one selection produces one dialog.
- [x] 4.2 Render ownership, remaining callers, missing-target explanations, and Cancel/Remove reference only/Remove reference and archive unused content choices; verify keyboard focus, accessible labels, preservation default, and shared-target archival prevention.
- [x] 4.3 Coordinate commit with autosave queues and affected open tabs; verify delayed browser saves cannot recreate archived paths and conflicts preserve unsaved input without reporting success.
- [x] 4.4 Bind undo/redo to archive and suppression recovery and add archive list/restore controls; verify undo restores all affected state, redo rechecks references, and newer-file conflicts stop safely.

## 5. Integration and delivery

- [x] 5.1 Run end-to-end scenarios for two diagrams referencing one target, removal of the last caller, retained-file reload, archival restart, mixed package descendants, and interrupted operations; verify no unintended resurrection, dangling caller, or content loss.
- [x] 5.2 Document deletion choices, archive recovery, and legacy behavior; verify instructions against a temporary initialized project and run web/Rust checks plus a production UI/CLI build.


## Verification evidence

- Web suite: 125 tests passed, including grouped deletion, cancellation, shared callers, undo/redo, and lost-response retry.
- Rust library suite: 130 tests passed, including archive ownership, API recreation guards, stale confirmation, cycles, restore collisions, confinement, and every partial apply/restore boundary.
- Daemon wrapper integration: both tests passed with local-server permissions.
- Browser smoke test in `/tmp/ssw-reference-deletion-smoke`: CMMN removal retained files and stayed absent after reload; explicit Show package link restored one link; context-menu and keyboard removal prompted; archive deletion and Undo restored files and reference; Redo refreshed confirmation; two BPMN callers preserved their shared target until the last caller was archived.
- Production web bundle and release CLI built. Archives are journaled under `.ss/archives/`; their original file contents are kept in the manifest's before-state rather than separate payload files.
- Deployed the release to `platform-cybling-ai`, restarted its daemon, and verified the served history/archive controls and archive/discovery endpoints. Installed binary matches the release build; all 893 pre-deployment schematic file checksums remained unchanged during installation.
