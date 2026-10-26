## 1. Capability Manifest Foundation

- [x] 1.1 Define the versioned operation-and-entity capability manifest format, including typed BPMN construction categories, standard properties, structural prerequisites, lifecycle flags, and a complete digest; verify serialization and digest stability with Rust and browser fixture tests.
- [x] 1.2 Build capability generation from the bundled BPMN metamodel plus adapter construction strategies, with no preferred BPMN entity allowlist; verify a generated inventory includes receive/send/script/business-rule tasks, specialized events, gateways, participants, lanes, data entities, artifacts, and standard connections.
- [x] 1.3 Embed and expose the same generated manifest in the Rust capabilities endpoint and browser bundle; verify a compatibility test compares complete manifest versions and digests rather than only operation names.
- [x] 1.4 Generate provider JSON Schema and compact capability guidance from the manifest; verify structured-output tests reject unknown namespaces and unsafe extensions while accepting discovered standard BPMN types.

## 2. Generic BPMN Operations

- [x] 2.1 Add the next-version generic typed operations for BPMN element creation, type/property updates, attachment or containment, connection, movement, and removal; verify schema tests cover required IDs, references, bounds, typed properties, and prohibit XML and paths.
- [x] 2.2 Normalize compatible existing specialized BPMN operations into the generic internal representation while retaining composition and Markdown operations; verify legacy fixture meanings and preview descriptions remain equivalent after normalization.
- [x] 2.3 Implement modeler execution for standard BPMN shape and containment categories through public services; verify create, serialize, reopen, undo, and coordinated restore tests across every discovered shape type.
- [x] 2.4 Implement typed event definitions, boundary attachments, event subprocesses, participants, lanes, data entities, and artifacts; verify focused lifecycle fixtures preserve BPMN semantics and diagram interchange state.
- [x] 2.5 Implement standard BPMN connection categories and endpoint validation, including sequence, message, association, and data-association relationships; verify valid category fixtures apply and serialize while invalid endpoint pairings produce structured diagnostics.
- [x] 2.6 Derive human-readable preview descriptions and rollback capture from normalized operations; verify every advertised BPMN capability has preview, apply, undo, serialization, and coordinated restore coverage.

## 3. Unified Preflight and Diagnostics

- [x] 3.1 Replace fail-fast string validation with a structured diagnostic type containing stable code, severity, location, repairability, safe message, and optional expected correction; verify unit tests serialize multiple diagnostics without leaking provider or credential data.
- [x] 3.2 Implement ordered in-memory proposal simulation over the revision-bound snapshot and collect all detectable schema, reference, identity, scope, status, property, relationship, and companion-document errors; verify one fixture returns all independent defects in one preflight result.
- [x] 3.3 Add request-aware topology and completeness assessment that distinguishes blocking execution defects from warnings about valid partial BPMN; verify implicit starts, omitted end events, event subprocesses, and intentional fragments are accepted while disconnected additions in a requested complete process are repairable findings.
- [x] 3.4 Make Rust preflight authoritative and reduce browser validation to manifest, correlation, live revision, locked-target, and staged-result safety checks; verify shared conformance fixtures produce no server-accept/browser-reject mismatches.

## 4. Provider Repair Pipeline

- [x] 4.1 Extend the provider-neutral interface with full-proposal repair using the original request, rejected candidate, manifest constraints, and complete diagnostics; verify fake, local CLI, and OpenAI adapter tests require a complete correlated replacement rather than a patch.
- [x] 4.2 Add one automatic repair attempt for candidates containing only repairable non-security errors, with an independent bounded timeout and existing cancellation/concurrency controls; verify a missing message-flow contract is repaired and revalidated before preview.
- [x] 4.3 Classify raw XML, executable content, path escape, credential material, and unsafe extension payloads as non-repairable; verify such candidates are rejected without being copied into a repair prompt.
- [x] 4.4 Re-run canonicalization, schema checks, semantic preflight, revision checks, and scope checks unchanged on repaired output; verify repair cannot bypass locked elements, operation limits, scope, or current-revision requirements.

## 5. Repair State and API

- [x] 5.1 Add bounded process-local repair records keyed by opaque random tokens with project/invocation scope, manifest version, revision, attempt count, and expiry; verify records expire and are removed on success, close, and daemon restart.
- [x] 5.2 Return safe structured diagnostics, `canRepair`, and an opaque token when automatic repair remains invalid; verify API contract tests never return the rejected candidate or sensitive provider content to the browser.
- [x] 5.3 Add the user-triggered repair endpoint with fresh-snapshot revision handling; verify a current token repairs the full candidate and a stale token regenerates from current durable context instead of replaying stale operations.
- [x] 5.4 Apply request-size, response-size, rate, cancellation, concurrency, and per-attempt timeout limits to generation and repair; verify limit and cancellation tests leave no proposal, repair record, or project mutation behind.

## 6. Browser Repair Experience

- [x] 6.1 Add `repairing` and `repairableError` assistant phases and retain safe diagnostic state for the open invocation; verify composer, stop, close, and focus behavior remain accessible in each phase.
- [x] 6.2 Replace the terminal red proposal error with an inline diagnostic card containing summarized issues, **Fix suggestion**, and **Continue interview** when repair is available; verify keyboard operation, accessible names, focus indication, and constrained-dialog scrolling in UI tests.
- [x] 6.3 Wire **Fix suggestion** to fresh snapshot collection and the opaque-token repair endpoint, rendering only fully validated replacements in the normal preview; verify rejected and in-flight repair candidates cannot expose an approval action.
- [x] 6.4 Wire **Continue interview** and dialog close to invalidate repair approval state and discard server repair records; verify the diagnostic summary can inform the current interview while all project files remain unchanged.

## 7. Compatibility, Documentation, and Release Validation

- [x] 7.1 Advance the assistant schema and registry version across browser, server, fake provider, local providers, OpenAI schema, inbox/runtime proposals, and external design protocol; verify incompatible versions fail before context transmission with an actionable message.
- [x] 7.2 Remove the browser `TYPES` whitelist and duplicated BPMN semantic policy after manifest conformance is active; verify repository search and tests show no narrower hand-maintained standard BPMN entity list remains.
- [x] 7.3 Add property-based/category conformance coverage for every discovered standard BPMN entity and focused end-to-end fixtures for receive tasks, specialized events, boundary events, event subprocesses, collaborations, lanes, data associations, artifacts, repair success, repair failure, and stale repair; verify `npm test --prefix software-schematic-web` and `cargo test --manifest-path software-schematic-cli/Cargo.toml` pass.
- [x] 7.4 Update AI assistant documentation with manifest-derived BPMN coverage, diagnostic meanings, automatic repair, **Fix suggestion**, privacy/retention, and valid partial-diagram behavior; verify documented examples match current API fixtures and UI labels.
- [x] 7.5 Build the production web bundle into the CLI assets and run the repository's release/packaging checks; verify the packaged application serves the matching manifest digest and completes a repaired proposal with rollback available.
