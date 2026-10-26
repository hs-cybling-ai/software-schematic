## Context

See `proposal.md` for motivation. Today the provider schema accepts arbitrary strings for BPMN types, the Rust validator does not enforce the browser's BPMN type set, the browser owns a separate fixed type allowlist, and cross-operation requirements are expressed only as fail-fast validation strings. The server validates before returning a candidate, converts ordinary validation failures to an unstructured HTTP 400 body, and therefore leaves the browser without either the rejected candidate or machine-readable repair context.

The bundled BPMN editor already delegates import, modeling, serialization, command-stack undo, and diagram interchange management to `bpmn-js`. The assistant must remain declarative and approval-gated: broad BPMN coverage cannot introduce raw XML, provider-selected paths, script execution, or direct file mutation.

## Goals / Non-Goals

**Goals:**

- Make valid standard BPMN diagram entities available to assistance based on actual modeler capabilities rather than a small product whitelist.
- Keep schemas, prompts, server and browser validation, execution, preview, undo, and rollback in conformance.
- Detect all actionable defects before preview and repair common model mistakes without losing the interview.
- Preserve revision binding, element scope, locked-element protection, explicit approval, and atomic recovery.

**Non-Goals:**

- Allowing providers to submit raw BPMN XML or arbitrary `bpmn-moddle` object graphs.
- Automatically enabling vendor or workflow-engine extension elements; those require separately registered typed capabilities.
- Treating every incomplete or unconventional but valid BPMN model as invalid.
- Automatically approving or applying either an original or repaired proposal.
- Broadening the separately bounded CMMN operation set.

## Decisions

### 1. Generate one capability manifest from modeler and metamodel support

A build-time capability generator will combine the bundled BPMN moddle descriptor, the editor adapter's supported public modeling commands, and small category-specific construction descriptors. The generated manifest will identify:

- standard BPMN shape, connection, attachment, containment, and supporting semantic types;
- allowable parent, host, source, and target relationships;
- typed standard properties and required event definitions;
- operation schemas and diagram applicability;
- preview, apply, undo, serialization, and coordinated restore support.

The manifest will be embedded in the Rust host and browser bundle, served from the capabilities endpoint, included by version in proposal requests, and used to construct provider JSON Schema and compact prompt guidance. Startup and tests compare a digest of the complete manifest, not only operation names.

The manifest will not enumerate a preferred subset of BPMN types. It may describe construction strategies by metamodel category—flow node, activity, event, gateway, participant, lane, data/artifact, connection, attachment—so new standard subtypes inherit support when their metamodel and public modeler behavior fit a proven strategy. Types requiring specialized construction declare that structure instead of being rejected merely for being specialized.

Alternatives considered:

- Expanding the existing `TYPES` set: simple, but repeats the current drift and fails the requirement to support BPMN broadly.
- Accepting arbitrary type strings: broad, but defers malformed or extension types to runtime and cannot provide reliable schema guidance.
- Sending raw XML: expressive, but breaks confinement, semantic preview, fine-grained validation, and safe reversal.

### 2. Introduce generic typed BPMN operations while retaining semantic preview

The next assistant schema version will add generic operations for creating BPMN elements, updating or replacing standard semantic types and properties, attaching or containing elements, and connecting endpoints. Operations carry stable IDs, `bpmnType`, typed standard properties, structural references, and layout information. They never carry XML or absolute/documentation paths.

Existing higher-level operations such as composition creation and Markdown replacement remain. Existing specialized BPMN operations may be normalized into the generic internal representation during migration so preview, validation, and execution share one pipeline. Human-readable preview descriptions are derived from the normalized operation plus manifest metadata rather than exposing generic property bags to the user.

Standard property values are validated against metamodel types. References are expressed as element IDs, and nested event definitions or supporting semantic objects use bounded typed structures. Arbitrary extension elements remain unavailable unless a future extension registers the same lifecycle guarantees.

### 3. Separate contract validity from design completeness

Preflight will apply ordered operations to an in-memory semantic projection of the current snapshot. It will collect diagnostics rather than fail at the first problem. Contract errors block preview: stale correlation, invalid structure, unresolved references, duplicate IDs, scope violations, locked targets, incompatible typed properties, unsafe content, or missing companion operations required by the Software Schematic contract.

Design-completeness checks use the user's request and the affected topology. Missing explicit start or end events, implicit starts, event subprocesses, disconnected deliberate fragments, and similar patterns are not globally invalid in BPMN. A request for a complete end-to-end process can make a missing trigger, outcome, or new-node connection a repairable completeness error; otherwise those findings are warnings shown in preview. This avoids turning design preferences into a restriction on BPMN.

Diagnostics use a stable envelope:

```json
{
  "code": "missingCompanionDocument",
  "severity": "error",
  "operationIndex": 7,
  "elementId": "Message_EscrowFundingRequest",
  "message": "Message flow requires edge-owned Markdown",
  "repairable": true,
  "expected": {
    "operationType": "replace_edge_markdown",
    "edgeId": "Message_EscrowFundingRequest"
  }
}
```

Provider and browser errors may include safe technical detail, but credentials, unrestricted provider bodies, and unsafe candidate payloads remain redacted.

### 4. Repair full proposals, never patches

After initial generation and canonicalization, the server runs schema, security, and semantic preflight. If all errors are repairable and the source revision remains current, it makes one automatic repair call. The repair prompt contains the original bounded request, rejected candidate, manifest version and relevant capability fragments, and the complete diagnostic list. It instructs the provider to return a full replacement correlated to the original request and source revision.

Full replacement avoids ambiguous patch ordering and lets the existing validator reason about one complete candidate. The replacement receives the same validation; no diagnostic is waived. Provider adapters expose proposal repair as the same structured-output primitive with a different prompt, so browser behavior remains provider-neutral.

Security-class failures are not sent back for repair. If malformed provider output cannot be retained safely, the UI receives a redacted non-repairable diagnostic and can continue the interview or regenerate.

### 5. Retain failed repair state by opaque invocation token

If automatic repair fails, the service stores a size-bounded repair record keyed by an opaque random token and scoped to the current project process and assistant invocation. The browser receives only safe diagnostics, token, source revision, and `canRepair`. The record contains the bounded request, candidate, manifest version, diagnostics, attempt count, and expiration; it is removed on success, invocation close, expiry, or daemon restart.

The inline error renderer presents diagnostics plus **Fix suggestion** and **Continue interview**. **Fix suggestion** submits the opaque token and a fresh scoped snapshot. If revisions match, the server performs another full-replacement repair. If they differ, it discards candidate operations and regenerates from the current snapshot and retained transcript. Rate, size, cancellation, and concurrency limits apply to repair calls.

An opaque token keeps untrusted model output out of browser-controlled repair requests and prevents the client from changing diagnostics to weaken the repair prompt.

### 6. Keep one authoritative validation engine and browser safety checks

The Rust preflight is authoritative for provider output and external design submissions. The browser revalidates correlation, current revision, manifest digest, locked targets, and the normalized staged result immediately before approval/application. Shared conformance fixtures verify identical accept/reject outcomes; browser checks are defense in depth rather than a separately authored semantic policy.

This avoids a plan passing the server and failing later because of an independent browser whitelist, while retaining protection against stale state and compromised transport.

### 7. Budget generation and repair independently

The current request timeout is too small to safely hide another provider call inside the same fixed budget. Initial generation and each repair attempt receive their own bounded provider timeout, while the entire UI operation remains cancellable and advertises the `generating` or `repairing` phase. Only one automatic repair is allowed; subsequent repair requires the user action. Existing concurrency limits include both generation and repair.

## Risks / Trade-offs

- **[Risk] Metamodel capability does not guarantee every modeler command combination works.** → Generate by tested construction category, require lifecycle conformance fixtures, and fail startup/build compatibility when advertised coverage lacks apply and restore behavior.
- **[Risk] Generic property operations could become an XML-shaped escape hatch.** → Admit only typed standard properties and ID references from the manifest, bound nested structures, and reject arbitrary extension elements and unknown namespaces.
- **[Risk] “All BPMN” creates a large testing matrix.** → Use category/property-based conformance tests across every discovered standard type, plus focused fixtures for specialized events, boundary attachments, event subprocesses, lanes, data associations, collaborations, and artifacts.
- **[Risk] Repair adds latency and provider cost.** → Make only one automatic attempt, show a repairing state, record attempt metadata, and require a user action for subsequent attempts.
- **[Risk] The model repeatedly produces the same invalid plan.** → Supply all diagnostics and exact manifest constraints, require full replacement, cap attempts, and preserve **Continue interview** as an escape path.
- **[Risk] Completeness rules accidentally constrain valid BPMN.** → Keep BPMN structural validity separate from request-specific design completeness and test implicit starts, no-end processes, event subprocesses, and partial design slices as accepted cases.
- **[Risk] Repair records retain project context longer than normal requests.** → Keep them process-local, bounded, short-lived, invocation-scoped, credential-free, and delete them on close, success, expiry, or restart.

## Migration Plan

1. Add the generated manifest and conformance gate while the existing schema remains active.
2. Implement generic normalized BPMN operations and adapter executors, then prove lifecycle coverage against discovered standard types.
3. Advance the assistant schema/registry version and update all providers, browser validation, preview, and external design protocol together.
4. Add structured preflight diagnostics while preserving a compatibility conversion for existing internal validation errors during rollout.
5. Add automatic repair, opaque repair records, and the inline repair UI.
6. Remove the old browser `TYPES` whitelist and duplicate semantic validators only after parity and end-to-end tests pass.

Rollback restores the prior schema version and disables repair endpoints/UI. Proposals carrying the new manifest version are rejected cleanly by older runtimes; no source diagram migration is required because persisted BPMN remains standard XML.

