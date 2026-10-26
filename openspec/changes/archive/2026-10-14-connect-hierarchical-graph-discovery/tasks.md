## 1. Resolve the authored diagram hierarchy

- [x] 1.1 Add a representative root → nested CMMN package → marketd service task → BPMN → exploded subprocess fixture using real supported editor encodings; verify expected canonical Names, source IDs, and target kinds against composition-navigation tests.
- [x] 1.2 Reuse or extract type-aware owner-relative composition resolution and record resolved-link dependencies; verify short/qualified Names, CMMN packages, BPMN targets, definitionRef occurrences, missing targets, and confinement cases.
- [x] 1.3 Build identities before relationships, emit canonical CONTAINS and REFERENCES, and normalize legacy COMPOSES_TO filters; verify parse-order independence, inline subprocess containment, shared diagrams, reference cycles, and nonduplicated alias results.
- [x] 1.4 Validate root reachability and reject incomplete authoritative snapshots with source diagnostics; verify missing targets retain their task with diagnostics, containment cycles preserve the previous snapshot, and no modeled task is silently skipped.

## 2. Persist and index independent name vectors

- [x] 2.1 Define versioned owner-bound name artifacts and deterministic Name/Label input including semantic owner context; verify round-trip validation rejects wrong owners, stale inputs, non-finite vectors, incompatible models, and dimensions without changing Markdown-header compatibility.
- [x] 2.2 Extend asynchronous derivation, backfill, rename/delete handling, and publication preconditions for name inputs; verify undocumented named nodes are embedded, obsolete results cannot overwrite current inputs, and unchanged description artifacts are reused.
- [x] 2.3 Import name records and description chunks into native Grafeo indexes with distinct roles and separate readiness; verify text-first startup, vector-only name discovery, Markdown-only concept discovery, and atomic vector publication without authoritative revision changes.
- [x] 2.4 Track hierarchy and name-input dependencies during incremental refresh; verify rename, target retargeting, deletion, and derived-artifact updates match clean full-build entities, relationships, retrieval, and revisions.

## 3. Unify MCP discovery and selected-boundary planning

- [x] 3.1 Add package-aware candidate ranking and deterministic bounded breadcrumbs with matching evidence roles; verify duplicate service labels across packages, shared callers, truncated paths, weak matches, and name/text fallback while vectors are pending.
- [x] 3.2 Share canonical downward traversal across graph scope resolution, Play/conversational plan creation, and work-item context; verify nested service descendants are included once while parent and sibling services stay excluded and open/locked entities remain context-only.
- [x] 3.3 Expose canonical relationship vocabulary, legacy filter compatibility, readiness, and actionable unresolved-target diagnostics through MCP; verify tool schema/response coverage and update managed guidance/examples consistently.
- [x] 3.4 Incorporate changed relationship contracts into plan revalidation; verify affected captured scopes become stale while unrelated source changes and embedding-only publications preserve build authority.

## 4. Validate the end-to-end workflow

- [x] 4.1 Exercise “plan the implementation of the marketd service in the cybling.storage package” against the representative fixture; verify it identifies the CMMN service task, exposes the complete root-to-design path, creates the same boundary as Play, and provides eligible downward process work items and revision-bound build context.
- [x] 4.2 Run the relevant Rust graph, embedding, MCP, runtime refresh, and plan suites plus repository-required checks; verify all pass and record bounded validation evidence for existing-project backfill and relationship compatibility.
