## Why

Selectable immutable build-plan revisions let a chat resume obsolete requirements and turn ordinary design edits into replanning and repeated verification. Design should act as live programming: one current task set per chat, with a continuous builder delivering narrow working functionality while the developer evolves the model.

## What Changes

- **BREAKING** Replace executable semantic-versioned plans with one durable live design/build session per project and chat. Historical records are read-only evidence, never selectable execution authority.
- Give each new High-thinking controller session a goal. Add `$task` for explicit goal work outside the design, with identity by goal/session and scope of change; `$build` is only a Low-thinking background-agent launcher, identical to Play. Systems are named BPMN pools and their attached Markdown holds configuration details shared with linked tasks.
- Identify design tasks uniquely by canonical node and scope of change. On node edits, evaluate associated tasks, retain valid work/IDs and completion, remove invalid work, and add new scopes. Remove all individual task pause/on-off/skip controls.
- Reconcile saved design changes into stable node-linked tasks: add, revise, cancel, or reopen only affected work; documentation describing additional behavior creates incremental work in the same queue.
- Set design/controller thinking to High and implementation subagent thinking to Low using native host settings.
- Make web Play start/resume execution and switch to Stop while agents run; chat remains fully equivalent.
- Keep a continuous dependency-aware builder running through ready work, waiting for changes when drained and continuing past independently blocked tasks.
- Support a conversational design coordinator and multiple concurrently executing host-native code writers in Codex and Dot, including normal remote/phone chat use, using the existing MCP task protocol. Sequential execution is a visible capability limitation, not the default design.
- Build the narrow happy path first. Treat BPMN pools as logical groups of functions or flows within a service, not automatic instructions to generate separate services.
- Remove and replace all current managed delivery guidance rather than appending another policy layer.
- Replace repeated whole-plan validation, mandatory microstep publishing, and unconditional contract generation with task-local authority, focused checks, and incremental interface documentation when relevant.
- **BREAKING** Replace `new`/`modify`/`locked`/legacy `open` with `open` (green, evaluate), `in-progress` (orange, tasks executing), and `closed` (white, do not evaluate). Opening or saving a design update triggers evaluation against node Markdown, linked nodes, and current implementation; satisfied nodes close automatically.
- Keep documentation minimal and implement exactly the designed behavior, without speculative features, persistence, failure flows, or application hardening.
- Never require developer actions in the web app: propose updates, review design-language changes, authorize, answer questions, and inspect execution through chat.
- Route required questions through the controller chat, including answers from the remote Codex app; release the waiting worker to another ready task.
- Render large saved BPMN changes with the BPMN-to-image tool and show the resulting flow image in chat.
- Preserve project isolation, safe cooperative pause, and truthful completion. Opening a node is implementation intent within the session, not a new per-node approval gate.

## Capabilities

### New Capabilities

- `live-design-sessions`: Chat-owned durable tasks, design reconciliation, continuous coordination, and live queue presentation.

### Modified Capabilities

- `versioned-build-plans`: Retire executable plan identity and version selection; preserve useful boundary and permission rules under session task authority.
- `diagram-delivery-skills`: Replace plan menus and stale-plan recovery with live session coordination and continuous narrow implementation.
- `software-schematic-editor`: Replace node status semantics and colors with the open/in-progress/closed lifecycle.
- `schematic-mcp`: Replace status eligibility, plan operations, and old permission guidance with current session operations, question exchange, and BPMN image delivery.

## Impact

Affects delivery_protocol.rs, project_runtime.rs, build_tracking.rs, workflow_graph.rs, schematic_mcp.rs, delivery_runtime.rs, managed Codex/Claude skill templates and upgrade fixtures, and web build-plan.js/main.js plus bundled assets. Adds portable worker coordination, task results, headless typed design updates, and Codex/Dot guidance; Use host-native execution and state-sharing features; no custom cloud/provider execution integration is required. Reuse the durable workflow graph as the sole workflow authority. Supersedes the executable-plan assumptions in simplify-active-build-task-tracking and add-interactive-build-plan-controls while retaining useful controls and evidence. This OpenSpec change is the implementation proposal; it does not create an application build plan. No implementation is included in this proposal.
