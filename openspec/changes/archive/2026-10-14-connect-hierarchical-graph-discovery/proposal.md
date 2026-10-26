## Why

Nested package and process diagrams must form one navigable system graph for MCP, planning, and building. The current loader and traversal can omit authored hierarchy links, while vector retrieval covers Markdown but not every node name, causing a request such as “plan the implementation of the marketd service in the cybling.storage package” to fail despite an authored model.

## What Changes

- Resolve authored nested CMMN packages and BPMN compositions through the shared composition rules and retain every reachable modeled entity.
- Standardize downward ownership as `CONTAINS` and exploded-process links as `REFERENCES`, with compatibility for existing `COMPOSES_TO` consumers.
- Validate root reachability and expose deterministic human-readable hierarchy breadcrumbs and actionable unresolved-link diagnostics.
- Persist asynchronous name embeddings for every named graph entity, alongside independently indexed authored Markdown descriptions, including entities without Markdown.
- Use package-qualified semantic discovery and the same downward traversal in MCP queries, plan creation, and build context; preserve status and selected-boundary authority.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `schematic-property-graph`: Complete typed hierarchy links, shared composition resolution, root connectivity validation, and entity-name vector indexing.
- `persisted-markdown-embeddings`: Add independently versioned name artifacts and asynchronous name backfill without requiring Markdown files.
- `schematic-mcp`: Package-aware discovery, readable graph paths, and canonical relationship compatibility.
- `versioned-build-plans`: Consistent downward traversal through nested packages and referenced process diagrams.

## Impact

Affects `software-schematic-cli/src/schematic_graph.rs`, embedding derivation/persistence and runtime refresh, `schematic_mcp.rs`, plan target derivation and work-item context, and their integration fixtures. Uses existing Grafeo indexes and embedding profiles; does not introduce another vector store. Existing project identities and authored diagrams remain authoritative. Derived graph/artifact formats and legacy relationship filters require compatibility handling.
