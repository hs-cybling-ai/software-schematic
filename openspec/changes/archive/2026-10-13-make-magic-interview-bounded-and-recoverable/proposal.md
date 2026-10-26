## Why

Magic-button interviews can consume hours and still end with a validation error instead of a usable diagram. Closing, failure, or restart can lose the design work, making the tool unreliable for its core purpose.

## What Changes

- Limit each magic invocation to four or fewer individual clarification questions, then automatically generate suggested diagram and documentation changes; allow an earlier Draw now action.
- Record unresolved details as visible assumptions instead of extending the interview. Preserve explicit approval before applying the suggested drawing.
- Save accepted answers, design decisions, documentation drafts, proposal outcomes, and recovery checkpoints locally before advancing the workflow; expose resume and export controls.
- Make invalid task types, missing start events, malformed provider output, cancellation, timeouts, and application failures recoverable states with bounded repair and no lost work or editor crash.
- Generate only capability-supported components, preflight and repair them before drawing, and never insert invalid components.
- Automatically resume context only for the exact selected object; isolate invalid objects and dependent connections so independent valid objects are still drawn after approval.
- Reconcile the existing fresh-invocation and ephemeral repair requirements with object-scoped recovery, while retaining scope, locked-element protection, revision validation, and atomic application.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `ai-diagram-assistance`: Bounded interviews, automatic suggestions, durable design capture, and recoverable failures.
- `software-schematic-editor`: Question progress, Draw now, saved session recovery, export, and resilient error controls.
- `project-runtime-daemon`: Durable magic-session records and recovery across restarts.

## Impact

Browser assistant state and UI in `software-schematic-web/src/main.js` and `assistant.js`; Rust assistant/provider, validation/repair, workflow storage, and runtime routes; shared versioned session contracts and regression fixtures. Existing completed `repair-invalid-ai-diagram-proposals` work is the baseline to audit and extend, not a substitute for reproducing the reported failures. No new provider or external storage dependency is required. Generated external design skills keep their independent workflow unless sharing a changed contract requires compatibility updates.
