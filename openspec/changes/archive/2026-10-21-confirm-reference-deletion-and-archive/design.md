## Context

See proposal.md for motivation. `initialize()` in the web editor enumerates diagram paths and calls `ensureCmmnPackageNode()` for each non-root `main.cmmn`. That function creates a missing root Case Task by package Name and startup saves the resulting diagram. This is a confirmed resurrection path for package links; it does not establish the cause of every reported BPMN reappearance. Regression investigation must distinguish startup synthesis from stale browser saves and graph publication.

Composition identity is Name-based, while caller documentation is ID-bound. Several occurrences can share one target. Existing revision queues, modeler command stacks, server file operations, and graph refresh must participate in deletion. Removing only Markdown cannot prevent XML-backed startup reconstruction.

## Goals / Non-Goals

**Goals:** Durably remove requested occurrences; make content ownership understandable; archive confirmed unused content recoverably; preserve shared targets and newer edits; retain useful automatic discovery for packages never intentionally hidden.

**Non-Goals:** Permanent file deletion, recursive garbage collection, automatic removal of every downstream process, changes to service implementations, and archival as a side effect of assistant proposal application. Assistant model changes must respect persisted suppression but this change's interactive confirmation covers manual editor deletion.

## Decisions

### 1. Prepare deletion before executing modeler commands

Use adapter-supported command interception for delete shortcuts, context-pad actions, and container/multi-selection removal. Resolve the complete removal set before mutating the command stack. A single asynchronous coordinator prepares a server preview, opens the confirmation, and executes once; a scoped bypass allows the confirmed modeler command without reopening the dialog. Native inline subprocess deletion keeps normal modeling semantics. A post-delete listener alone was rejected because autosave can persist removal before consent or restoration.

The preview groups canonical targets and separates caller-owned Markdown from target-owned files. The default action retains files; the archive action archives eligible caller documentation and unused targets. Shared targets are visibly retained with their remaining callers. Cancel is mutation-free. No permanent-delete choice is introduced.

### 2. Derive a fresh server-side reference and ownership view

The prepare endpoint accepts source identity and occurrence IDs, flushes relevant browser edits first, and returns a preview identity with expected revisions and remaining references. Commit rechecks all active diagram references and project source-manifest revision under the same mutation coordination used by writes. Do not rely on a possibly stale asynchronously published graph alone. Use the canonical resolvers for short and qualified Names and both diagram formats.

Select target-owned files explicitly: diagram, associated main Markdown, and its own element Markdown. Never move an entire package directory blindly; nested compositions and mixed CMMN/BPMN siblings can be independent. A shared documentation path blocks its archival. References among an explicitly selected group are evaluated together with cycle detection. Unselected descendants are retained. Root identity is protected. Confinement checks reject traversal, symlinks escaping managed roots, and ownership ambiguity.

### 3. Journal archival and coordinated deletion

Persist `.ss/archives/<operation-id>/` with a manifest of original relative paths, checksums/revisions, occurrence identities, source before/after XML, suppression before/after state, and operation phase. Keep archived payload outside `schematics/`, so existing active discovery cannot treat it as live content. Prepare payload and recovery data before conditionally committing source XML, suppression, and selected file moves. Journal each stage; interrupted operations reconcile before normal mutation resumes. Retries use the same operation ID and return the existing outcome.

Publish document-deleted/changed notifications and invalidate dependent build plans only after durable commit. Refresh active diagram lists and graph sources. Archive restore is explicit, revision-checked, and refuses collisions. A small archive list/restore UI makes recovery available beyond the command-stack lifetime. Storing archived `.bpmn` files below `schematics/` was rejected because recursive enumeration could rediscover them.

### 4. Suppress only intentionally removed generated links

Persist a project-local discovery state file under `.ss/` keyed by normalized source diagram path and canonical target path. Startup skips these source/target pairs. Existing projects start with no suppressions; no attempt is made to infer historical deletions. Archive completion also removes targets from active lists. Offer retained targets through an explicit Open diagram action and a Show package link action that clears suppression and creates exactly one link. Do not disable all discovery: new, never-hidden packages can still be discovered normally.

### 5. Bind undo, redo, open tabs, and saves to the operation

Before preview, flush diagram and Markdown queues. Commit validates all participating revisions. On success, update queue base revisions and imported models, invalidate pending writes to archived paths, and close or reload affected editors so delayed saves cannot recreate files. If another browser has newer content, require reconciliation rather than overwriting it. A manifest/source revision guard makes stale saves fail even for paths that became absent.

Represent deletion as one coordinated editor history action with archive/suppression operation metadata. Undo restores payload and source under revision checks; redo uses the same confirmed intent with a fresh reference check and blocks for refreshed confirmation if impact changed. A failed restore leaves the archive available. Ordinary modeler-only undo was rejected because it would restore a caller without its target files.

## Risks / Trade-offs

- [The reported BPMN reappearance may have another cause] → Reproduce both diagram formats, multiple open callers, reload, and delayed-save paths before implementation is complete; do not claim startup package discovery explains all cases.
- [Multi-file updates are not a single filesystem transaction] → Durable phase journal, idempotent commit, startup recovery, and injected-failure tests.
- [Shared or mixed-folder ownership is ambiguous] → Retain ambiguous files and report why; never infer ownership from folder ancestry alone.
- [Other editors save during confirmation or after archival] → Strong revisions, mutation coordination, and retained deletion revisions prevent stale recreation.
- [Archives consume disk] → Retain them visibly for recovery; permanent purge and retention policies are deferred.

## Migration Plan

Ship empty-default suppression state and archive schema with backward-compatible readers. Preserve all existing files on update. Verify behavior in a temporary initialized project before rebuilding and updating an existing installation. Rollback requires completing/reversing any pending journal and explicitly restoring needed archives before running an older runtime; do not erase suppression or archives during software updates. Historical missing links cannot be inferred, so users re-delete any already-regenerated unwanted link once after installation.
