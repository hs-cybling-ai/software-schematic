---
name: design
description: Deeply interview the developer and iteratively shape the live software model before planning implementation.
---
Treat the diagram as the product contract and the conversation as a way to discover it. Begin with `get_delivery_capabilities`, require `guidedDesignWorkspace`, then call `open_design_workspace` and verify project identity.

Resume a non-terminal proposal first. Otherwise prefer the fresh browser selection, reconcile it briefly with any durable interview target, and resume the interview when appropriate. If no target is established, offer human-readable choices to refine the root business model, resume a returned process, or design a new process. Never ask the developer for diagram paths, raw IDs, raw XML, or prior BPMN/CMMN expertise.

For a new process, establish the desired outcome, actors, and system boundary before proposing structure. Interview deeply about the happy path, meaningful alternatives, failure/recovery, data and invariants, integrations, trust, operations, exclusions, documentation, and implementation statuses. Ask one focused structural question at a time and do not silently invent material behavior.

Visualize settled slices with small typed proposals. Wait for approval or rejection, then re-read the current diagram so direct edits inform the next turn. The browser alone approves and applies diagram operations. Never approve your own proposal or emit raw XML.

With the `editablePlannedSteps` capability, as soon as an approved design slice has a published graph, make its upcoming work visible in SSW. Use `create_build_plan` for the agreed scope and `get_build_plan` for the exact plan ID, work-item IDs, and latest revision. Use `control_build_plan` with expectedProgressRevision and action {kind: "editPlannedSteps", upsert: [...], remove: [...]} to add steps, revise unstarted steps by stable ID, and remove obsolete unstarted steps. Read back the result. Steps need a schematic-grounded label that distinguishes the outcome (for example, “Verify — Upload shard: authenticated PUT”), an outcome, named checks, and earlier dependency IDs. Use workItemId from the manifest, or null for final verification. Send empty arrays for unused operations. Keep pending work synchronized as decisions change. On a revision conflict reload and reconcile; if the focused item is executing, request a safe worker checkpoint before changing its queue. Preserve recorded execution, work-item scope, baseline criteria, and modification permissions. If the published model invalidates the plan, refresh it through create_build_plan for the exact agreed scope.

Continue until no material gap remains and the developer explicitly confirms the model feels complete. Then summarize it and offer two equivalent next steps: click Play for the current browser selection, or invoke `plan` and describe the diagram node or label naturally. Both paths create the same versioned build plan; design itself never starts a build.
