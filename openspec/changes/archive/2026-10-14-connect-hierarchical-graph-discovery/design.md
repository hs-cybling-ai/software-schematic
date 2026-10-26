## Context

See proposal.md for motivation. `schematic_graph.rs` currently queues compositions by appending `main.bpmn`, emits `COMPOSES_TO`, and establishes some containment while entities are still being inserted. Missing composition files cause modeled nodes to be skipped. Existing specifications already require mixed CMMN/BPMN reachability, stable URNs, atomic snapshots, and status-constrained plans. Markdown vectors are derived asynchronously and imported into Grafeo; node names currently lack independent persisted vector coverage.

## Goals / Non-Goals

**Goals:** One authored, root-reachable model with deterministic relationship semantics, independently indexed name and description evidence, and consistent downward scope behavior across MCP and build workflows.

**Non-Goals:** Infer ownership from arbitrary filesystem nesting, include orphan diagrams as authority, change authored status rules, implement marketd itself, or introduce another vector store.

## Decisions

1. **Use typed shared composition resolution.** Extract or reuse the existing editor/runtime Name resolver for supported package and process links. Resolve short Names against the semantic owner, honor qualified overrides, preserve target diagram kind, and confine paths. Apply CMMN definitionRef metadata to occurrences before resolving links. Record a resolved-link manifest once and consume it during discovery, graph assembly, dependency invalidation, and diagnostics. A generic “every Name is a composition” rule would misinterpret ordinary members; folder scanning would invent authority. Unnamed inline subprocesses retain inline ownership. Named but not-yet-created designs remain reachable authored tasks with an explicit unresolved-target diagnostic and no invented reference edge. This preserves the editor’s existing NotCreated design workflow; malformed existing targets still fail publication. Confirm supported package element encodings against editor fixtures during implementation.

2. **Separate ownership and references.** `CONTAINS` represents owned diagram elements and explicitly authored nested packages. `REFERENCES` represents a modeled caller's exploded diagram. A readable path is root diagram → package anchor/container → nested CMMN diagram → service task → BPMN diagram → process nodes. Do not add a direct diagram-to-diagram reference that bypasses the business task. Build all entity identities first, then assemble relationships from resolved identities, so parse order cannot change ownership. Validate all entity and chunk reachability before atomic publication. Multiple callers and reference cycles are permitted; containment cycles are invalid. Traversals use visited sets and deterministic ordering.

3. **Maintain relationship compatibility at query boundaries.** Emit canonical relationships once. Normalize legacy `COMPOSES_TO` filter input to `REFERENCES`, advertise the alias, and update all internal traversals and managed examples together. Avoid storing duplicate aliases, which inflate counts and scope walks. Stable entity URNs remain unchanged; graph contract fingerprints must account for relationship changes and invalidate affected prior plans through existing stale-plan rules.

4. **Store name vectors independently of Markdown.** Use a versioned derived cache beneath `.ss/embeddings/names/`, keyed by a safe hash of owner URN with the full owner recorded inside the artifact. Inputs are canonical resolved Name, falling back to Label; include semantic owner context in a deterministic versioned input recipe for package discrimination. Persist exact input hash, owner, role, model/version, dimensions and finite vector. Do not create Markdown for undocumented nodes or modify XML with vector data. Existing Markdown headers retain their format and independent hashes. Renames invalidate name artifacts; description edits invalidate only description chunks. Coalesce worker jobs by owner and role, recheck durable source before publication, and remove or ignore deleted owners. Derivation uses existing runtime embedding infrastructure and publishes atomic artifacts; loading only validates/imports vectors.

5. **Retrieve evidence, then resolve modeled scope.** Index name records and description chunks in the existing native Grafeo retrieval facilities with distinct roles. Aggregate evidence by entity, use qualified package and hierarchy context to distinguish candidates, and retain confidence/separation rules. Exact Name matches remain useful when vectors are pending. Avoid treating a referenced diagram match as automatic authority to select an arbitrary caller; ambiguous callers remain candidates. Return deterministic bounded breadcrumbs, evidence roles, source citations, and separate name/description readiness. Reuse one downward relationship predicate in scope derivation, plan creation, and focused work-item context. Incoming paths provide discovery context only, never additional implementation authority.

## Risks / Trade-offs

- Resolution may expose previously hidden missing targets → include owner, authored Name, expected diagram kind, and repair guidance; preserve the prior complete snapshot.
- Shared processes can yield multiple valid breadcrumbs → return bounded deterministic alternatives and explicit truncation rather than fabricate a single owner.
- Name embeddings increase derivation volume → deduplicate identical profile/input work, coalesce changes, and keep text-first startup and independent readiness.
- New relationship semantics can stale existing plans → compare selected-scope contracts and apply normal revalidation; never silently rewrite persisted plan authority.
- Incremental refresh can retain obsolete links or vectors → track typed link and name-input dependencies; use a complete rebuild whenever impact cannot be proven.

## Migration Plan

Ship canonical relationships and alias handling together with traversal updates. Rebuild derived snapshots from authored source, keep existing Markdown vectors, and asynchronously backfill name artifacts. Verify full/incremental equivalence, project startup, and existing plan revalidation. Rollback restores the prior runtime; independently stored name artifacts can be ignored and authored diagrams and Markdown need no conversion.
