## Why

AI-generated diagram proposals frequently fail after generation because the provider schema, Rust validator, browser validator, and modeler executor do not share one description of what can be created. The resulting plain red error leaves the user with no way to repair an otherwise useful suggestion, while the current narrow BPMN type allowlist also rejects valid standard BPMN entities such as receive tasks.

## What Changes

- Replace the product-maintained BPMN entity allowlist with capability discovery derived from the bundled BPMN modeler and BPMN 2.0 metamodel. Valid standard BPMN entities SHALL NOT be rejected merely because their type was not enumerated by Software Schematic.
- Expand structured operations so AI proposals can create, update, replace, attach, connect, move, and remove the full range of standard BPMN diagram entities supported by the bundled `bpmn-js`/`bpmn-moddle` runtime, without permitting raw XML, code execution, or unrestricted extension payloads.
- Generate provider schemas, prompt capability guidance, server validation, browser validation, preview descriptions, execution, undo, and rollback coverage from one versioned operation-and-entity capability manifest.
- Add a proposal preflight that simulates the resulting graph and returns all structured validation and design-completeness diagnostics in one response, including missing companion Markdown, unresolved references, disconnected additions, and request-specific missing start/end behavior.
- Distinguish invalid or unexecutable proposal operations from valid-but-incomplete BPMN design. Valid BPMN constructs and intentionally partial diagrams remain allowed; design-quality findings become repair input or preview warnings unless the requested change explicitly requires a complete connected process.
- Automatically make one bounded repair attempt by returning the rejected candidate, current snapshot, capability manifest, and complete structured diagnostics to the same provider and requiring a full replacement proposal.
- If automatic repair still fails, retain an opaque repairable candidate for the open invocation and show an actionable error card with **Fix suggestion** and **Continue interview** actions instead of a terminal red message.
- Revalidate every repaired proposal against the current revision and existing approval boundary; no failed or repaired candidate mutates project content before explicit approval.
- Add conformance and end-to-end tests covering broad BPMN entity support, schema/validator/executor parity, multi-error diagnostics, repair success and failure, stale repair attempts, and unchanged rollback guarantees.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `ai-diagram-assistance`: Broaden structured assistance to all standard BPMN entities supported by the bundled modeler, establish one capability source of truth, add structured multi-error preflight diagnostics, and provide bounded automatic and user-triggered proposal repair.
- `bpmn-diagram-editing`: Require the editor adapter to expose modeler-derived standard BPMN entity capabilities so assistant operations do not impose a narrower product-specific entity whitelist.

## Impact

- Rust assistant plan schemas, provider prompts, validation errors, proposal generation, timeout handling, and repair endpoints/state.
- Browser assistant state, error rendering, proposal validation, previews, modeler execution, undo, and coordinated rollback.
- BPMN adapter capability discovery and generic typed BPMN element/property/connection operations.
- Versioned assistant context and operation registry contracts; the registry/schema version will advance.
- Existing CMMN behavior remains bounded by its explicit operation registry and is not broadened by this change.
- Documentation and tests for local providers, OpenAI structured output, browser contracts, and cross-runtime conformance.
