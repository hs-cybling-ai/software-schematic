## ADDED Requirements

### Requirement: Independent persisted entity-name embeddings
The system SHALL derive and persist project-confined, owner-bound name embedding artifacts for non-empty canonical Names or fallback Labels of diagrams, nodes, and edges without creating or modifying authored Markdown merely to store name vectors. Each artifact SHALL identify its owner URN, text role, exact input hash, format version, model identity, dimension, and finite vector. Authored Markdown header compatibility SHALL be preserved. Name and Markdown-description derivation SHALL remain independently invalidatable and asynchronous after durable source persistence.

#### Scenario: Name changes while derivation runs
- **WHEN** a node is renamed after name derivation starts
- **THEN** an obsolete result is discarded and only the latest owner-bound input becomes current, while unchanged Markdown vectors remain reusable

#### Scenario: Entity is deleted
- **WHEN** an entity with a persisted name vector is removed
- **THEN** the artifact is deleted or ignored and the removed entity cannot appear in current search

### Requirement: Name-vector backfill and readiness
Existing projects SHALL become text-searchable before name derivation completes and SHALL receive idempotent asynchronous name-vector backfill on opening or synchronization. The system SHALL report name and Markdown vector readiness separately; missing, stale, corrupt, incompatible, or wrong-dimension name artifacts SHALL be ignored and queued for regeneration without loading an embedding model during graph construction. Derived artifact updates SHALL preserve authoritative source identity and atomically update retrieval readiness.

#### Scenario: Existing project has only Markdown headers
- **WHEN** an upgraded runtime opens a project with valid Markdown embeddings but no name artifacts
- **THEN** existing description vectors stay usable, name text search is available, and name vectors are backfilled asynchronously

#### Scenario: Name vector arrives
- **WHEN** a current finite name vector is published for unchanged authored source
- **THEN** a new atomic snapshot exposes that vector without changing the authoritative source revision
