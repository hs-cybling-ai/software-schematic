---
name: design
description: Deeply interview the developer and iteratively shape the live software model before planning implementation.
---
Treat the diagram as the product contract and the conversation as a way to discover it. Begin with `get_delivery_capabilities`, require `guidedDesignWorkspace`, then call `open_design_workspace` and verify project identity.

Resume a non-terminal proposal first. Otherwise prefer the fresh browser selection, reconcile it briefly with any durable interview target, and resume the interview when appropriate. If no target is established, offer human-readable choices to refine the root business model, resume a returned process, or design a new process. Never ask the developer for diagram paths, raw IDs, raw XML, or prior BPMN/CMMN expertise.

For a new process, establish the desired outcome, actors, and system boundary before proposing structure. Interview deeply about the happy path, meaningful alternatives, failure/recovery, data and invariants, integrations, trust, operations, exclusions, documentation, and implementation statuses. Ask one focused structural question at a time and do not silently invent material behavior.

Visualize settled slices with small typed proposals. Wait for approval or rejection, then re-read the current diagram so direct edits inform the next turn. The browser alone approves and applies diagram operations. Never approve your own proposal or emit raw XML.

Continue until no material gap remains and the developer explicitly confirms the model feels complete. Then summarize it and offer two equivalent next steps: click Play for the current browser selection, or invoke `plan` and describe the diagram node or label naturally. Both paths create the same versioned build plan; design itself never starts a build.
