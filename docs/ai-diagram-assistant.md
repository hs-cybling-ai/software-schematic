# AI diagram assistant

Software Schematic exposes the same proposal workflow from two magic actions: the persistent diagram palette sends the complete active diagram, while an eligible node's context palette marks that node as the primary target. The dialog always identifies its scope and provider before transmission.

## Configuration

The local setup automatically uses Codex when its CLI is installed, otherwise Claude Code. An explicit project selection can also be saved with:

```sh
./ssw auth login
./ssw auth status
```

Codex is preferred when both CLIs are installed. Select Claude explicitly with `./ssw auth login --provider claude`. SSW launches the provider's official browser sign-in and stores only the project provider selection in `.ss/assistant.json`; it never receives account passwords, MFA codes, session cookies, or access tokens. `./ssw auth logout` delegates to the selected CLI and removes the project selection.

Local providers run ephemerally with tools disabled, a read-only sandbox or plan permission mode, no conversation persistence, and the same strict operation-plan schema used by the API provider. SSW remains solely responsible for validating, previewing, approving, and applying changes.

The deterministic local provider is available only when explicitly selected and is intended for testing:

```sh
SSW_ASSISTANT_PROVIDER=fake ./ssw
```

To use OpenAI, configure the Rust host process, never browser JavaScript or project files:

```sh
SSW_ASSISTANT_PROVIDER=openai OPENAI_API_KEY=... ./ssw
```

`SSW_ASSISTANT_MODEL` optionally selects the model. The only allowed OpenAI target is `https://api.openai.com/v1/responses`; a different or non-HTTPS `SSW_ASSISTANT_ENDPOINT` is rejected before project context is sent. Provider credentials are not returned by project metadata, included in previews, embedded in `.ss`, or written to diagrams and Markdown.

## Context and limits

Requests contain a versioned semantic graph of nodes and flows, stable IDs, BPMN types, labels, composition links, transient `open`/`new`/`modify`/`locked` hints, active diagram Markdown, and node Markdown for node-scoped requests. Pending diagram and Markdown edits are flushed first. Context is limited to 256 KiB, prompts to 16,000 characters, request bodies to 512 KiB, responses to 512 KiB, proposals to 64 operations, two concurrent requests, and 30 seconds per user-triggered repair attempt. Optional Markdown may be truncated and disclosed; required diagram structure is never silently removed.

The assistant capability contract is generated from the bundled BPMN 2.0 metamodel and the editor's construction strategies. The same version and complete digest are embedded in the browser and Rust service. It covers discovered standard flow nodes—including receive, send, script, and business-rule tasks—events and event definitions, gateways, subprocesses, participants, lanes, data entities, artifacts, choreography and conversation nodes, plus standard sequence, message, association, data-association, conversation-link, and conversation-association connections. This is not a preferred-node allowlist: when the bundled standard metamodel changes, the generated manifest and provider schema change together. Vendor namespaces, raw XML, executable expressions, and arbitrary extension payloads remain outside the assistant boundary.

## Review, application, and recovery

Provider output is an untrusted declarative plan. In addition to the existing convenience operations, generic typed BPMN operations can create any advertised standard shape, attach boundary events, apply typed event definitions and safe properties, connect advertised standard relationships, move or remove elements, and update diagram or element Markdown. Code, shell commands, raw patches, arbitrary XML, unknown operations, escaped paths, duplicate IDs, stale revisions, unsafe properties, and changes to locked nodes are rejected.

Before a proposal can reach preview, the service simulates its operations against the revision-bound snapshot and returns structured diagnostics for every independently detectable problem. Diagnostic codes identify issues such as `duplicateId`, `unknownEndpoint`, `unsupportedBpmnType`, `missingCompanionDocument`, and `disconnectedCreatedElement`; each diagnostic also says whether repair is safe. Start and end events are not universally required by BPMN, so valid partial diagrams and implicit starts are accepted. Disconnected additions become a repair finding only when the request explicitly asks for a complete or end-to-end process.

Magic interviews ask at most **four individual clarification questions**, one at a time. They generate **Suggested updates** automatically as soon as enough context is available or after the fourth answer. **Draw now** generates an earlier preview. Unresolved details appear as assumptions rather than another interview round. **Refine changes** accepts additional user-supplied details without resetting the question budget. An explicit explanation-only request can be answered without drawing.

Each selected object has its own saved context, keyed by project, diagram, invocation kind, and stable object ID. Reopening the same magic button automatically resumes its saved answers and documentation; selecting another object never reuses that context. Diagram magic has its own diagram-scoped session. **Start fresh** explicitly deletes only that session. Answers are saved before calling a provider. If storage fails, input stays in the composer and dependent generation/application stops; **Export notes** includes pending input.

Recovery records and readable design notes live beneath `.ss/workflows/magic/<session-id>/session.json` and `notes.md`. They survive dialog close, failed generation, and daemon restart. They are excluded from the schematic source manifest. The records retain bounded inputs, decisions, documentation drafts, diagnostics, and application outcomes; provider credentials and copied context corpora are excluded. Storage allows 256 object sessions, up to 512 KiB each, and does not silently evict unfinished work. Export and explicitly delete an old session when capacity is full.

Generation uses the shared typed capability schema to construct valid components, including required host/parent relationships and owned documentation. Detectable defects receive one bounded full-proposal repair attempt. Invalid components are never inserted. If repair cannot fix one object, its dependency group and connections requiring it are omitted; independent valid objects still reach the approval preview. Draft documentation for omitted objects remains saved. Global safety and stale-revision errors remain blocking and recoverable; validation is never waived.

No mutation occurs during generation or preview. Approval commits exactly the validated preview. Magic application captures and saves before-state per dependency group, rolls back a failed group, continues independent valid groups, and reports applied/skipped/failed groups precisely. If rollback or checkpointing fails, further application stops. An interrupted application offers **Recover interrupted drawing** using its saved before-state; previously completed independent groups remain intact. A retry refreshes the diagram and uses current IDs and revisions so successful objects are not duplicated. Successful changes expose **Revert assistant change**.

Closing or stopping generation preserves the object’s design and invalidates in-flight response authority. Provider/API failures leave **Draw now**, **Export notes**, and close available. Local CLI provider processes have bounded output and timeout/termination; their blocking work runs away from the async request loop. Old external proposal/repair endpoints retain their versioned contract and opaque, process-local repair tokens; magic recovery no longer depends on those tokens.

## Provider extension boundary

The Rust `AssistantProvider` contract consumes the normalized request and returns the same versioned operation plan regardless of provider SDK. Claude and Gemini adapters can therefore be added beside the OpenAI and fake adapters without changing the dialog, context builder, validators, preview, or executor. A future local MCP server can expose the same read/propose/apply engine to Codex, Claude Code, or Gemini while retaining the approval and confinement rules.
