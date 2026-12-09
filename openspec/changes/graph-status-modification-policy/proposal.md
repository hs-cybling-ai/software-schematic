## Why

Build and plan currently treat both open and locked graph items as context only. Developers need three distinct behaviors: automatic work for new/modify, explicit permission before changing open items, and an absolute block for locked items.

## What Changes

- Apply one automatic/ask/block policy across plan and build skills for Codex and Claude.
- Allow reachable open items to be proposed as conditional work without granting modification authority.
- Require explicit, item- and change-scoped approval before every proposed modification of open behavior, including supporting effects and generated contracts. Selection, Play, plan creation, and a generic build request are not approval.
- Keep locked items immutable to agents and preserve existing graph boundaries, revision checks, and sequential claims.
- Align runtime planning, scope resolution, approval evidence, managed guidance, and status descriptions with the policy. Retain canonical status `locked`; do not rename persisted values.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `diagram-delivery-skills`: Apply automatic/ask/block behavior in plan and build adapters.
- `versioned-build-plans`: Represent conditional open work and revision-bound permission evidence without weakening locked exclusions.
- `schematic-mcp`: Resolve open candidates and enforce conditional modification authority through plan tools.
- `software-schematic-editor`: Explain open as permission-required while preserving colors, persistence, and manual editing.

## Impact

Generated adapters in software-schematic-cli/src/delivery_runtime.rs; managed guidance in lib.rs; graph eligibility and scope discovery in schematic_graph.rs; build records and claims in project_runtime.rs; MCP contracts in schematic_mcp.rs; editor status explanations; delivery/MCP documentation and relevant tests. Existing plans without approval evidence grant no open modification authority. No new dependency or status migration is intended.
