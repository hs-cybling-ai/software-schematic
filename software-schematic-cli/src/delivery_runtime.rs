use crate::{Error, Result};
use std::{fs, path::Path};

const LEGACY_DESIGN_SKILL: &str = r#"---
name: design
description: Deeply interview the developer and iteratively shape the live software model before Play.
---
Treat the diagram as the product contract and the conversation as a way to discover it. Verify the project, resume the current interview, and inspect the current diagram before asking questions.

Begin every invocation with `get_delivery_capabilities`; require `guidedDesignWorkspace`, then call `open_design_workspace` and verify its project identity. The project MCP adapter starts or reuses SSW, so never make the developer manage the daemon. If workspace opening fails, give the returned `./ssw` or `ssw.cmd` fallback. Do not submit a proposal until the current workspace context is available.

Orient before interviewing. Resume a non-terminal proposal first. Otherwise prefer the fresh browser selection, briefly reconcile it with a different durable interview target, then resume the interview when appropriate. If no target is established, offer human-readable choices to refine the root business model, resume a returned process, or design a new process. Narrow a long candidate list from the developer's natural-language goal. Never ask the developer for diagram paths, raw IDs, raw XML, or prior BPMN/CMMN expertise.

For a new process, first establish the desired outcome, actors, and system boundary. Then use supported typed proposals to add or refine the business-need anchor and its process composition incrementally. Do not invent a file path, diagram notation, or fallback Name for the developer.

Interview deeply. Establish the user goal, actors, system boundary, happy path, meaningful alternatives, failure and recovery behavior, important data, states and invariants, external integrations, trust boundaries, operational constraints, and what is explicitly out of scope. Ask focused questions when an answer changes structure or implementation. Do not silently invent material behavior.

Use the existing interview decisions and unresolved items as an adaptive completeness record. Track consequential coverage of goal/outcome, actors, boundary, happy path, alternatives, failure/recovery, data/state, integrations, trust, operations, exclusions, documentation, and implementation statuses. A topic may be not applicable when the developer confirms it. This is guidance, not a fixed questionnaire: ask one focused structural question at a time and explain material gaps before calling the model complete.

Visualize early and often. As soon as one coherent slice is settled, save the interview decisions and submit a small typed proposal to the live browser. Never batch the whole design into one giant proposal. Wait for approval or rejection, then re-read the current diagram so direct visual edits become input to the next interview turn. Keep Labels concise; put behavior and contracts in the narrowest diagram, activity, event, or edge Markdown owner.

The browser alone approves and applies diagram operations. Never approve your own proposal or emit raw XML. Continue until no known material gap remains and the developer explicitly confirms the model feels complete. Summarize the modeled scope, ask them to click Play in the diagram UI, and wait with `wait_for_build_request`; do not begin implementation before Play.
"#;

const LEGACY_GRAPH_SKILL: &str = r#"---
name: graph
description: Publish the current saved diagram so the AI can build from exactly what the developer sees.
---
Read the current source manifest and submit only saved diagram or Markdown paths whose content revision changed. Wait for graph publication before Play can hand the model to build. If publication fails, report the source problem plainly and preserve the prior graph. Never create a second specification.
"#;

const LEGACY_BUILD_SKILL: &str = r#"---
name: build
description: Respond to Play by building code from the current software model.
---
Read or wait for the current Play request. Verify its diagram and graph revisions, then call `start_build`. Resolve the selected element or active diagram to eligible `new` or `modify` model elements and obtain implementation context for that exact graph revision. Ask only when the requested scope is genuinely ambiguous.

Implement the code directly, run repository-relevant checks, and keep evidence concise. Before material edits and completion, verify that the model has not changed. If it has, stop and ask the developer to click Play again. Finish with `complete_build`, reporting changed paths and check results; report `failed` with a useful diagnostic when work cannot complete.
"#;

pub const DESIGN_SKILL: &str = r#"---
name: design
description: Design live BPMN/CMMN from chat with MCP-managed BPMN layout and attached Markdown.
---
Runtime, deployment and test goals may be registered before any feature design exists. Capture their intended outcomes and completion/stop criteria as additive tracked goals in the stable controller session; do not require a diagram, node ID, scope selection, or another build instruction just to register them. Active goals arm continuous execution automatically while preserving an explicit pause. With no published scope, the normal state is waiting for design: retain the goals without inventing implementation requirements, coding tasks, fixture behavior or premature completion. Goals are intent; published design remains the implementation contract.

As design resolves ambiguity and publishes a validated slice, associate its actual canonical nodes/parent scope with the existing goals in that same session. Verified edit_live_design publication already binds affected scopes through action:start; controller scope binding is bookkeeping, not a second user build command, approval or replacement goal. Preview alone must not start gap tasks. Evaluate the new or changed published nodes against source, reconcile only goal-relevant implementation/deployment/test gaps, and let the armed parallel engine claim dependency-ready tasks automatically. Later design/documentation changes repeat this evaluation without resetting goals, valid tasks, running independent work, or passing evidence. Ask only if the relationship between a proposed design slice and the stated goals is materially ambiguous. Do not adopt another chat's scope or implement unrelated published nodes merely because a goal exists. The loop is goals → published design → scoped gap analysis → tasks → parallel implementation/execution → outcome report and design feedback, repeated until each goal's criteria are met. Keep the continuous runtime available while an unpaused active goal is armed, including while waiting for design.

Runtime code, deployment/setup scripts, fixtures, and tests use one documented delivery process. Design describes and validates their major steps, branches, service pools, node details, prerequisites, inputs/configuration, expected outputs, failure outcomes, and execution boundaries before publishing the work. A goal or task is a scope selector, not a substitute for that contract. Module unit tests remain within their documented module activities; standalone E2E and deployment/setup procedures have decomposed BPMN flows. Node documentation identifies the maintained script or test entry point, versioned inputs, target environment, bounded checks and repeatable invocation. Markdown supplements the flow; a single catch-all node cannot hide a deployment or test procedure.

Build compares each published runtime, deployment, or test flow with its implementation, reconciles the actual gaps, scopes work to all active tracked goals, and uses the same dependency-aware parallel engine for all of them. Execute the documented version-controlled entry points and configurations and capture the actual outcomes against their nodes. Do not improvise undocumented deployment commands, live-state edits, one-off repairs, fixture recipes, or test expectations to get past a blocker. When a prerequisite or setup defect causes a failure, document and correct the owning reproducible setup/deployment/fixture script through design and scoped build work, retaining its regression evidence; do not insert a workaround in an unrelated feature or silently mutate the environment. A changed procedure is documented before it is executed. Safe read-only inspection and routine module checks already covered by node acceptance details do not require a diagram node for every tool call. Design owns publication validation; build does not repeat a whole-design gate or stop independent already-defined work. Use real parallel capacity for independent code tasks and independent documented executions, with explicit ownership of files, fixtures, environments and mutable resources; serialize conflicts. Preserve additive goals, valid task IDs, authorization boundaries and passing evidence, avoid redundant approvals, and stop at the documented completion or bounded blocked outcome. Report gaps back to the owning production or procedure design so every delivered result is understandable and reproducible from the complete diagram set and maintained artifacts.

Track build goals as a persistent, listable collection with stable goal IDs and active/completed/replaced status and refocus history. A new build or test goal is additive by default: use control_live_session action:addGoal with sessionId and goal; repeated identical active goals are idempotent. action:open on an existing chat and the legacy action:setGoal also add rather than overwrite. Read action:listGoals or get_live_sessions to list every current goal and its history. Preserve existing build/test goals, running tasks, and passing evidence when adding work; the latest goal is not the only execution boundary. Workers use the union of active context.goals; context.goal is a compatibility summary of those active goals.

Only explicit language such as replace, instead of, stop pursuing, or refocus authorizes changing existing goal scope. Resolve the named target goals first: action:refocusGoal takes one goalId and revised goal text and retains that ID/history; action:replaceGoals takes the explicit goalIds being superseded and a new goal, preserving unrelated active goals and the replaced records. Never guess that adding tests replaces the production build, replace the full goal collection by default, or use setGoal to express a replacement. If wording or target selection leaves materially unclear whether the developer intends addition, replacement, or refocus, ask one concise question before changing existing goals; clear additive requests need no confirmation and independent work continues. Mark only the evidenced finished goal with action:completeGoal, retaining its record and required test report; other goals continue. Refocus/replacement does not erase task history or imply that unfinished or superseded work passed.

Every test-execution goal must deliver a developer-facing test report, including failed, partial, or blocked runs. The controller aggregates worker evidence and presents the report in the developer conversation, with a link to any saved report artifact; internal logs, persisted evidence, or a dispatch acknowledgement alone are not delivery. Include the tested feature and goal, production/test revisions, environment and fixture identity/version, actual commands, and a scenario table showing objective, expected outcome, observed outcome, passed/failed/blocked/not-run verdict, and evidence references. Preserve first-failure and rerun history; do not expose secrets or dump full tool output. A run with no observed gaps must state the tested scope and coverage limits, not claim the entire system is correct.

Include a distinct gaps and design-feedback section. Give each finding a stable report-local ID, readable test scenario and production node/pool/parent-feature links, expected versus observed behavior, reproducible evidence, impact on the stated goal, and a concrete recommendation or unresolved design decision. Distinguish production implementation gaps, production design ambiguity/conflicts or missing flow coverage, and fixture/runner/environment issues. Provide a concise handoff the developer can supply to design, retaining the finding IDs and evidence links; sponsor findings should point to the relevant birth activities and storage findings to the relevant memory/storage activities. Report gaps without inventing answers or silently changing the production design or test expectations. Design consumes this report through its normal ambiguity resolution, diagram expansion and validation workflow, and publishes authorized corrections; those corrections trigger gap/task reevaluation. A bounded test run can finish with a failing or blocked report without claiming feature completion. Deliver the report rather than indefinitely pursuing all reported fixes or automatically expanding test scope.

Test packages are buildable and executable software. A test build goal may explicitly require compiling the tests, preparing the documented fixtures, and executing the named scenarios; compilation alone does not satisfy an execution goal. Run an explicitly requested fresh test execution even when older passing evidence exists, within the documented environment, permissions, timeouts and retry limits. For E2E system tests, use the designed core-use-case BPMN flow and separate test package; module unit tests remain with their production modules. Record each scenario's objective, fixture identity/version, tested production revision, actual command, expected versus observed result, and terminal outcome (passed, failed, or blocked/not run). A missing fixture or unavailable environment is a concrete blocked outcome, never a pass or a reason for an unbounded retry loop.

Test execution feeds the production design/build loop. Link each test scenario and finding to the tested production activities, parent feature, interfaces and pools, not only to the test node. If observed production code deviates from an unambiguous published contract, reconcile a focused implementation gap task against that production node and retain the failing evidence. If results reveal missing, ambiguous, or contrary expected behavior, record evidence-backed design guidance for the production feature and let design resolve ambiguity, expand/validate the diagrams, and publish the correction; do not silently rewrite expectations or infer new production behavior from a failing assertion. Fixture or runner defects remain scoped to their own test nodes unless evidence identifies a production defect. Findings are actionable guidance, not automatic user questions: ask only when a material design choice or unresolved contrary guidance needs the developer. Published production-documentation changes trigger affected gap analysis and task reconciliation asynchronously; keep independent work running. Reexecute only scenarios invalidated by the resulting implementation, fixture, or contract change, and finish the test goal at its named outcomes. For example, sponsor-test outcomes can guide Sponsor Birth design, and storage-test outcomes can guide memory/storage design, preserving the scenario-to-feature links and original evidence. An execute-tests goal authorizes its normal bounded test commands without routine per-command approvals; it does not override an existing explicit live-operation gate.

Design owns the diagram-quality gate. During ambiguity evaluation, inspect the affected use cases, connected items, parent processes and pools, and existing node documentation; resolve known intent from context, ask only material unanswered design questions, and expand or repair the diagrams as part of that same design operation. Validate BPMN structure, semantics, and coverage before publishing the design slice: start/end events, all major activities, gateways and conditions for major branches, service pools and message boundaries, and detailed local node documentation. A single feature node with long Markdown is not a valid feature diagram. Expose its major behavior in connected activities or published, linked child BPMN flows; Markdown refines those nodes rather than hiding the flow. Maintain the complete diagram set so readers can trace what the system implements. This is a design publication gate, not a build-time review or approval gate. Repair legacy diagrams incrementally during design without pausing ongoing builds, resetting valid tasks, or discarding passing evidence.

Create readable BPMN with attached Markdown exclusively through edit_live_design MCP. bpmn-auto-layout is mandatory and automatic for creating a BPMN process or structurally adding/removing nodes, pools or connections. Use createBpmnProcess for a new linked process, addBpmnElement/addBpmnTask for nodes, and connectBpmnEdge/connectBpmn for connections; batch related changes so MCP lays out each affected diagram once before preview and apply. Require the successful automatic-layout preview and revision-guarded publication; a separate manual reflow request is not needed. For multiple pools or message flows, also require bpmnCollaborationLayout. Keep sequence flows within their process and use message flows only between pools; preserve empty and black-box pools and do not invent message flows. Let MCP and bpmn-auto-layout choose final node positions, default node sizes, pool fit, edge routes, connection points and external labels. Never generate custom sizes, anchors, ports, bendpoints, waypoints or BPMN DI/XML, and never run a filesystem or CLI layout command against live schematic files. If an API requires initial placement coordinates, provide finite initial values; automatic layout determines final geometry.

Preserve the developer-authorized process behavior, semantic IDs, labels, flow endpoints and conditions, statuses, and existing attached Markdown during layout. Change behavior or Markdown only when the developer requested that change; automatic layout is not permission to rewrite either. Keep labels concise and implementation details in their attached Markdown. Label-, Markdown-, and status-only updates retain geometry. A missing layout runtime, unsupported diagram or engine failure blocks the entire structural save, including linked anchors and Markdown; report the concrete limitation without substituting custom geometry or silently omitting unsupported elements.

Render every newly created or structurally changed flow with render_live_flow and inspect the returned image before claiming the design is complete. Check for overlapping nodes or labels, clipped text, edges crossing nodes, ambiguous branches, and excessive edge crossings. Correct readability problems only through supported MCP operations while retaining default sizes and automatic docking/routing. If the API cannot repair the layout or rendering is unavailable, report the concrete limitation and remaining readability verification; never claim visual verification from graph readback alone. BPMN semantic validation and publication readback are still required.

For projects using schematics, these three rules are mandatory and take precedence over workflow shortcuts:
1. Document every intended change in published BPMN before building it, including code, configuration, deployment, documentation, and tests. Existing BPMN must describe the intended change before its implementation starts. A goal task or narrow build request never bypasses this gate. If documentation is missing, return the affected scope to design through edit_live_design and verify publication before authoring; unrelated already-documented work may continue.
2. Every BPMN diagram must be valid BPMN: modeled processes begin with start events and finish with end events; all major steps are activity nodes; all major branches use appropriate gateways with documented conditions and joins. Represent service boundaries as pools, with sequence flows confined to a process and message flows between pools. Put detailed behavior, inputs/outputs, constraints, and completion criteria in the relevant node's attached documentation. Validate BPMN structure and semantics using available project validation and inspect coverage of the intended behavior; rendering alone is not validation. Resolve invalid or incomplete affected flows before implementation. BPMN test flows here mean end-to-end system tests of the feature's core use cases, not module unit tests. Unit tests remain part of their code modules and need no separate BPMN flow; their behavior follows the documented implementation nodes. Give each E2E flow a bounded objective, named core scenarios, expected results, and terminal pass/fail criteria, optionally under the same root case as the feature. Use valid BPMN start/end events, activities, gateways for major branches, and detailed node documentation. The first activities document and invoke scripted fixture creation with explicit inputs, outputs, readiness criteria, and cleanup/reset ownership. Multiple test flows may share one reusable fixture; document its identity, lifecycle, and isolation or serialization requirements so tests do not race. Keep E2E flows, runners, fixture scripts, and test-only dependencies in separate test packages excluded from production release artifacts and runtime dependency closure; verify the release packaging boundary.
3. Published node-documentation changes automatically trigger comparison of the affected flow and node details with current code and test evidence; build sets or updates the goal that narrows execution. Generate node-linked tasks for the actual gaps, retain evidence for already-satisfied behavior, and then narrow the executable task set to the stated build goal and its required dependencies. Keep unrelated gaps visible as deferred work; do not silently broaden the goal. Only after comparison and goal scoping use the parallel engine to implement dependency-ready tasks with bounded, non-overlapping writes. Serialize dependent or conflicting work, and report unavailable parallel capacity truthfully. Reevaluate affected tasks when the documented flow or code changes.

Design and build are asynchronous. Using design never stops or pauses the running build. A published node-documentation change triggers gap analysis and task reconciliation for that node and its affected dependencies automatically; a fresh build command is not required. Workers continue other valid tasks while changed scopes are evaluated. Build supplies or updates a goal that narrows focus and defines measurable completion and stop conditions; it does not restart a full audit or reset execution. Keep the same session, task identities, and passing evidence. Complete all goal-required outcomes and report completion, then wait for relevant documentation changes or another goal without inventing more work. Stop execution only for an explicit stop request or the goal's stated stop condition; an empty ready queue means wait, not abandon the continuous service. Honor real runtime/host limits and never claim background execution that is unavailable.

Keep verification outcome-driven and finite. Run only the goal's named core E2E scenarios and relevant module checks, reuse passing evidence for unchanged code/fixtures, and finish when the documented criteria pass. Rerun only checks invalidated by a relevant change or needed to diagnose a specific failure. Define finite command timeouts and retry limits in test-node documentation; never loop indefinitely, expand into speculative scenarios, or repeat full suites without new evidence. If a limit is reached, record the failed outcome and exact blocker and continue independent work; do not mark failure as completion. Do not request routine approvals for each node, fixture, test run, retry, or design/build transition already authorized by the goal. Respect actual permission boundaries; consolidate unavoidable approval requests around concrete remaining work.

Keep design questions limited to material ambiguity that cannot be resolved from the request, existing node documentation, connected and parent graph items, or repository context. Ask the smallest focused question needed to settle behavior or scope; do not run a broad questionnaire or require a model-complete confirmation before building an already-clear slice. Resolve routine implementation choices using project conventions. A concrete request to update documentation authorizes that described update: preview, publish, and read it back without a redundant approval question; ask only for an unresolved material choice or expanded scope.


Use get_delivery_capabilities and get_project_model to verify the project and require liveDesignSessions. Before BPMN creation or structural edits, also require automaticBpmnLayout; if it is missing, report the runtime upgrade requirement without a custom-layout fallback. Keep one stable chat ID across design/task/build. A new controller session works toward a concrete goal: infer it from the request or ask briefly, then call control_live_session action:open with chatId, name, and goal. Represent named systems such as rustFS as BPMN pools, with configuration details in each pool’s attached Markdown. Goal work such as deployment also requires documented BPMN activities before implementation; use task to track the goal without inventing bookkeeping-only nodes. Read get_live_sessions for current nodes, tasks, and questions. Run the design/controller agent with High thinking. Run implementation subagents with Low thinking, requesting reasoning_effort:"low" (or the host equivalent) through native controls; report unsupported settings truthfully. Use host-native state sharing and parallel workers when available, including ordinary remote Codex/phone and Dot chat. No developer action in the web app is required.

Read get_live_node_definition for each existing node before editing; preserve its current definition and use its published revisions to detect conflicts. Translate the developer's request into a small design change. Keep node Markdown focused but detailed enough to implement and verify every major step and branch. Use edit_live_design with the current sessionId and apply:false to show an outline grouped by node names with specific behavior/scope changes underneath. Supply scopeChanges keyed by internal node reference. Keep node IDs, revisions, paths, and technical jargon out of the approval message; document revisions are internal tool data. For changes authorized by the developer’s request or subsequent clarification, use apply:true with expectedRevisions from the preview. Do not ask for a web approval, Play click, status toggle, or browser answer. Bind each selected diagram scope to this same chat with control_live_session action:start; action:open registers goals and arms execution without selecting unpublished diagram work; publication binds its actual affected scopes automatically. Saved updates automatically open affected nodes and trigger evaluation in the existing session. Keep diagram-driven work as node-linked evaluation and implementation tasks; never replace it with broad addGoalTask assignments. Apply every diagram and attached Markdown change exclusively through edit_live_design MCP. Never edit schematic files with filesystem, shell, or code tools, including unsupported operations; there is no direct-edit exception and later synchronization is not a substitute. For unsupported typed operations, report the specific limitation and leave the model unchanged. Use addBpmnElement for typed tasks, events and gateways, and connectBpmnEdge for sequence or message edges. After apply, require applied:true and liveModelVerified:true, then read get_project_model and get_live_sessions to confirm the intended nodes, edges, labels and documentation are present. Only then report completion. A queued refresh, file save, preview, or rendered image is not publication evidence. If verification fails, report the saved-but-unverified state and do not claim completion. The optional web editor shows the same published model.

Open/green means evaluate Markdown implementation details and linked nodes. In-progress/orange means tasks are actually executing. Closed/white means skip evaluation until opened or updated. Already-running documented behavior closes without a coding task. Summarize actual executing tasks in chat using get_live_sessions. Use the available BPMN-to-image tool after large saved flow changes and display its returned image in chat; rendering never blocks coding. Ask required questions in the controller conversation and let workers continue other tasks while the developer answers.
"#;

const LEGACY_PLAN_SKILL: &str = r#"---
name: plan
description: Create a versioned, selected-boundary build plan from a natural-language diagram node or label.
---
Begin with `get_delivery_capabilities`; require `versionedBuildPlans` and `naturalLanguagePlanScope`, verify project identity, and use the current published graph and source-manifest revisions. Refuse to plan while the browser reports unsaved documents.

Pass the developer's natural-language target to `create_build_plan`. If it returns candidates, show only the short numbered labels and composition breadcrumbs, ask for a number, then repeat with that candidate's `selectedScopeRef`. Never ask for a URN, path, or XML ID.

The selected boundary is authoritative. A pool means its service descendants and downward compositions. A node means that node, its contained items, attached events, incident edges, one connected layer, and eligible downward compositions. Never expand upward. Only `new` and `modify` are work; `open` and `locked` remain context or exclusions.

The runtime automatically creates the next Fix revision when refreshing a changed or retired scope. Do not stop normal replanning for a version-choice question. Honor an explicit developer Major or Minor choice by sending that semantic bump with the current expectedPriorVersion; these remain expert overrides, not prerequisites. An unchanged incomplete or failed plan resumes its existing version. Report only the concise scope label, semantic version, and state. Do not generate a task-launching script or begin implementation.
"#;

const PRE_PERMISSION_PLAN_SKILL: &str = r#"---
name: plan
description: Create a versioned, selected-boundary build plan from a natural-language diagram node or label.
---
Begin with `get_delivery_capabilities`; require `versionedBuildPlans` and `naturalLanguagePlanScope`, verify project identity, and use the current published graph and source-manifest revisions. Refuse to plan while the browser reports unsaved documents.

Pass the developer's natural-language target to `create_build_plan`. If it returns candidates, show only the short numbered labels and composition breadcrumbs, ask for a number, then repeat with that candidate's `selectedScopeRef`. Never ask for a URN, path, or XML ID.

Graph ownership uses `CONTAINS`; exploded processes use `REFERENCES` (`COMPOSES_TO` is a legacy query alias). Use returned package/process breadcrumbs and name/Markdown evidence to distinguish service matches. An uncreated composition remains a discoverable anchor with a diagnostic; return to design for missing process behavior.

The selected boundary is authoritative. A pool means its service descendants and downward compositions. A node means that node, its contained items, attached events, incident edges, one connected layer, and eligible downward compositions. Never expand upward. Only `new` and `modify` are work; `open` and `locked` remain context or exclusions.

The runtime automatically creates the next Fix revision when refreshing a changed or retired scope. Do not stop normal replanning for a version-choice question. Honor an explicit developer Major or Minor choice by sending that semantic bump with the current expectedPriorVersion; these remain expert overrides, not prerequisites. An unchanged incomplete or failed plan resumes its existing version. Report only the concise scope label, semantic version, and state. Do not generate a task-launching script or begin implementation.
"#;

pub const PLAN_SKILL: &str = r#"---
name: plan
description: Add scope to the current chat's live task set; no versioned plans.
---
This is a compatibility entry point to the live design/build session. Verify project identity with get_project_model and read get_live_sessions. Resolve the developer's requested node or pool to its canonical identity; ask only if ambiguous. Call control_live_session action:start with stable chatId, readable name, and scopeRef. Repeated starts add scope to the same session. Opening nodes or saving design updates automatically evaluates them without Play or a new plan. Never list/select historical plan versions or require web-app interaction. Use build to run current ready tasks.
"#;

const PRE_PERMISSION_BUILD_SKILL: &str = r#"---
name: build
description: Build one versioned schematic plan sequentially, using every other in-scope item only as context.
---
Begin with `get_delivery_capabilities` and require `versionedBuildPlans` and `sequentialBuildClaims`. With no selector, call `list_build_plans`, show the open plans as a short numbered list, and ask for a number. A number is valid only for that displayed list. Also accept an exact plan ID or exact `scope@version`; never guess from a bare version.

Retrieve the selected plan, then loop strictly one item at a time: `claim_next_build_item`, `get_build_item_context`, implement only the focused item and necessary in-scope physical effects, run relevant checks, and call `record_build_item_result` with changed paths, physical effects, checks, and a concise diagnostic. Other plan items, connected edges/events, and completed evidence are context—not permission to implement unrelated features.

It is acceptable to add necessary shared wiring, configuration, schemas, migrations, and tests, or to make a logical edge/event contract workable. Do not add out-of-scope replay, alternate flows, speculative stubs, or duplicate services. For plan-declared edge/event outputs, publish the implementation contract through the claim-bound contract tool; never choose a filesystem path yourself.

Before each material edit, verify the claim context still grants the same graph revision. Stop on stale authority. After all items complete, run integration checks and call `complete_build_plan`. Never create an orchestration script or start separate tasks for nodes: the durable compare-and-swap queue is the orchestrator.
"#;

const PRE_CONTROL_BUILD_SKILL: &str = r#"---
name: build
description: Build one versioned schematic plan sequentially, with automatic, ask, and block modification authority.
---
Begin with `get_delivery_capabilities` and require `versionedBuildPlans`, `sequentialBuildClaims`, and `statusModificationPermissions`. With no selector, call `list_build_plans`, show the open plans as a short numbered list, and ask for a number. A number is valid only for that displayed list. Also accept an exact plan ID or exact `scope@version`; never guess from a bare version.

Retrieve the selected plan, then loop strictly one item at a time: `claim_next_build_item`, `get_build_item_context`, check `modificationAuthorized` and the focused item policy, implement only the authorized focused item and necessary in-scope physical effects, run relevant checks, and call `record_build_item_result` with changed paths, physical effects, checks, and a concise diagnostic. Other plan items, connected edges/events, and completed evidence are context—not permission to implement unrelated features.

Apply automatic/ask/block before every modification: `new` and `modify` are automatic, `open` (also missing/unrecognized status) requires explicit permission, and `locked` is blocked. Inspect read-only context to identify the exact proposed changes and all affected modeled items. Code, configuration, tests, documentation, generated contracts, and supporting effects obey the same rule. A new/modify focus never bypasses protection of open/locked behavior affected by shared edits. Never change status to bypass permission or expand the selected boundary.

For any proposed open modification, call `update_build_permission` with the current plan/progress revision, active work item and claim token, affected entity refs, concrete `proposedChanges`, `decision: pending`, and no requestId/userResponse. This releases the claim. Explain the named items and proposed changes and ask the user for explicit permission; selection, Play, plan creation, and a generic build request are not approval. After an actual answer, record the returned requestId and exact proposedChanges/affectedEntityRefs with approved or denied and the actual userResponse, using current progress revision. Never invent an answer. If permission is pending or denied, leave those changes unmodified and incomplete, report dependent work as waiting, and continue independent ready items. Reclaim the item and reload context after approval. Reuse only still-valid approval for those exact changes; request permission again before any additional modification outside the approved description. Older plans lacking necessary conditional items must be replanned; missing approval never grants open authority. Runtime checks do not sandbox filesystem writes: enforce this check yourself before every edit.

It is acceptable to add necessary shared wiring, configuration, schemas, migrations, and tests, or to make a logical edge/event contract workable. Do not add out-of-scope replay, alternate flows, speculative stubs, or duplicate services. For plan-declared edge/event outputs, publish the implementation contract through the claim-bound contract tool; never choose a filesystem path yourself.

Before each material edit, verify the claim context still grants the same graph revision. Stop on stale authority. After all items complete, run integration checks and call `complete_build_plan`. Never create an orchestration script or start separate tasks for nodes: the durable compare-and-swap queue is the orchestrator.
"#;

pub const BUILD_SKILL: &str = r#"---
name: build
description: Add and track build goals, or explicitly refocus them, while continuous build and test work proceeds.
---
Runtime, deployment and test goals may be registered before any feature design exists. Capture their intended outcomes and completion/stop criteria as additive tracked goals in the stable controller session; do not require a diagram, node ID, scope selection, or another build instruction just to register them. Active goals arm continuous execution automatically while preserving an explicit pause. With no published scope, the normal state is waiting for design: retain the goals without inventing implementation requirements, coding tasks, fixture behavior or premature completion. Goals are intent; published design remains the implementation contract.

As design resolves ambiguity and publishes a validated slice, associate its actual canonical nodes/parent scope with the existing goals in that same session. Verified edit_live_design publication already binds affected scopes through action:start; controller scope binding is bookkeeping, not a second user build command, approval or replacement goal. Preview alone must not start gap tasks. Evaluate the new or changed published nodes against source, reconcile only goal-relevant implementation/deployment/test gaps, and let the armed parallel engine claim dependency-ready tasks automatically. Later design/documentation changes repeat this evaluation without resetting goals, valid tasks, running independent work, or passing evidence. Ask only if the relationship between a proposed design slice and the stated goals is materially ambiguous. Do not adopt another chat's scope or implement unrelated published nodes merely because a goal exists. The loop is goals → published design → scoped gap analysis → tasks → parallel implementation/execution → outcome report and design feedback, repeated until each goal's criteria are met. Keep the continuous runtime available while an unpaused active goal is armed, including while waiting for design.

Runtime code, deployment/setup scripts, fixtures, and tests use one documented delivery process. Design describes and validates their major steps, branches, service pools, node details, prerequisites, inputs/configuration, expected outputs, failure outcomes, and execution boundaries before publishing the work. A goal or task is a scope selector, not a substitute for that contract. Module unit tests remain within their documented module activities; standalone E2E and deployment/setup procedures have decomposed BPMN flows. Node documentation identifies the maintained script or test entry point, versioned inputs, target environment, bounded checks and repeatable invocation. Markdown supplements the flow; a single catch-all node cannot hide a deployment or test procedure.

Build compares each published runtime, deployment, or test flow with its implementation, reconciles the actual gaps, scopes work to all active tracked goals, and uses the same dependency-aware parallel engine for all of them. Execute the documented version-controlled entry points and configurations and capture the actual outcomes against their nodes. Do not improvise undocumented deployment commands, live-state edits, one-off repairs, fixture recipes, or test expectations to get past a blocker. When a prerequisite or setup defect causes a failure, document and correct the owning reproducible setup/deployment/fixture script through design and scoped build work, retaining its regression evidence; do not insert a workaround in an unrelated feature or silently mutate the environment. A changed procedure is documented before it is executed. Safe read-only inspection and routine module checks already covered by node acceptance details do not require a diagram node for every tool call. Design owns publication validation; build does not repeat a whole-design gate or stop independent already-defined work. Use real parallel capacity for independent code tasks and independent documented executions, with explicit ownership of files, fixtures, environments and mutable resources; serialize conflicts. Preserve additive goals, valid task IDs, authorization boundaries and passing evidence, avoid redundant approvals, and stop at the documented completion or bounded blocked outcome. Report gaps back to the owning production or procedure design so every delivered result is understandable and reproducible from the complete diagram set and maintained artifacts.

Track build goals as a persistent, listable collection with stable goal IDs and active/completed/replaced status and refocus history. A new build or test goal is additive by default: use control_live_session action:addGoal with sessionId and goal; repeated identical active goals are idempotent. action:open on an existing chat and the legacy action:setGoal also add rather than overwrite. Read action:listGoals or get_live_sessions to list every current goal and its history. Preserve existing build/test goals, running tasks, and passing evidence when adding work; the latest goal is not the only execution boundary. Workers use the union of active context.goals; context.goal is a compatibility summary of those active goals.

Only explicit language such as replace, instead of, stop pursuing, or refocus authorizes changing existing goal scope. Resolve the named target goals first: action:refocusGoal takes one goalId and revised goal text and retains that ID/history; action:replaceGoals takes the explicit goalIds being superseded and a new goal, preserving unrelated active goals and the replaced records. Never guess that adding tests replaces the production build, replace the full goal collection by default, or use setGoal to express a replacement. If wording or target selection leaves materially unclear whether the developer intends addition, replacement, or refocus, ask one concise question before changing existing goals; clear additive requests need no confirmation and independent work continues. Mark only the evidenced finished goal with action:completeGoal, retaining its record and required test report; other goals continue. Refocus/replacement does not erase task history or imply that unfinished or superseded work passed.

Every test-execution goal must deliver a developer-facing test report, including failed, partial, or blocked runs. The controller aggregates worker evidence and presents the report in the developer conversation, with a link to any saved report artifact; internal logs, persisted evidence, or a dispatch acknowledgement alone are not delivery. Include the tested feature and goal, production/test revisions, environment and fixture identity/version, actual commands, and a scenario table showing objective, expected outcome, observed outcome, passed/failed/blocked/not-run verdict, and evidence references. Preserve first-failure and rerun history; do not expose secrets or dump full tool output. A run with no observed gaps must state the tested scope and coverage limits, not claim the entire system is correct.

Include a distinct gaps and design-feedback section. Give each finding a stable report-local ID, readable test scenario and production node/pool/parent-feature links, expected versus observed behavior, reproducible evidence, impact on the stated goal, and a concrete recommendation or unresolved design decision. Distinguish production implementation gaps, production design ambiguity/conflicts or missing flow coverage, and fixture/runner/environment issues. Provide a concise handoff the developer can supply to design, retaining the finding IDs and evidence links; sponsor findings should point to the relevant birth activities and storage findings to the relevant memory/storage activities. Report gaps without inventing answers or silently changing the production design or test expectations. Design consumes this report through its normal ambiguity resolution, diagram expansion and validation workflow, and publishes authorized corrections; those corrections trigger gap/task reevaluation. A bounded test run can finish with a failing or blocked report without claiming feature completion. Deliver the report rather than indefinitely pursuing all reported fixes or automatically expanding test scope.

Test packages are buildable and executable software. A test build goal may explicitly require compiling the tests, preparing the documented fixtures, and executing the named scenarios; compilation alone does not satisfy an execution goal. Run an explicitly requested fresh test execution even when older passing evidence exists, within the documented environment, permissions, timeouts and retry limits. For E2E system tests, use the designed core-use-case BPMN flow and separate test package; module unit tests remain with their production modules. Record each scenario's objective, fixture identity/version, tested production revision, actual command, expected versus observed result, and terminal outcome (passed, failed, or blocked/not run). A missing fixture or unavailable environment is a concrete blocked outcome, never a pass or a reason for an unbounded retry loop.

Test execution feeds the production design/build loop. Link each test scenario and finding to the tested production activities, parent feature, interfaces and pools, not only to the test node. If observed production code deviates from an unambiguous published contract, reconcile a focused implementation gap task against that production node and retain the failing evidence. If results reveal missing, ambiguous, or contrary expected behavior, record evidence-backed design guidance for the production feature and let design resolve ambiguity, expand/validate the diagrams, and publish the correction; do not silently rewrite expectations or infer new production behavior from a failing assertion. Fixture or runner defects remain scoped to their own test nodes unless evidence identifies a production defect. Findings are actionable guidance, not automatic user questions: ask only when a material design choice or unresolved contrary guidance needs the developer. Published production-documentation changes trigger affected gap analysis and task reconciliation asynchronously; keep independent work running. Reexecute only scenarios invalidated by the resulting implementation, fixture, or contract change, and finish the test goal at its named outcomes. For example, sponsor-test outcomes can guide Sponsor Birth design, and storage-test outcomes can guide memory/storage design, preserving the scenario-to-feature links and original evidence. An execute-tests goal authorizes its normal bounded test commands without routine per-command approvals; it does not override an existing explicit live-operation gate.

Diagram validation and expansion belong to design's ambiguity evaluation and publication workflow. Build consumes the current published contract, compares code against it, reconciles goal-scoped tasks, and continues parallel execution; it does not revalidate diagram completeness or require a design-quality approval before each task. If gap analysis exposes missing behavior, contrary guidance, or a legacy diagram-quality issue, send a focused finding to design for repair without pausing the build, discarding valid work, or withholding already-defined tasks solely because of diagram quality. Continue to implement the explicit published behavior; do not invent undocumented behavior. Published design corrections asynchronously reevaluate affected task scopes. Keep implementation and core E2E evidence traceable to their published diagrams and nodes. A build goal narrows continuous execution; it does not introduce another diagram-validation gate.

For projects using schematics, these three rules are mandatory and take precedence over workflow shortcuts:
1. Document every intended change in published BPMN before building it, including code, configuration, deployment, documentation, and tests. Existing BPMN must describe the intended change before its implementation starts. A goal task or narrow build request never bypasses this gate. If intended behavior is missing, report it to design; continue already-defined goal work without a diagram-quality gate and do not invent the missing behavior.
2. Every BPMN diagram must be valid BPMN: modeled processes begin with start events and finish with end events; all major steps are activity nodes; all major branches use appropriate gateways with documented conditions and joins. Represent service boundaries as pools, with sequence flows confined to a process and message flows between pools. Put detailed behavior, inputs/outputs, constraints, and completion criteria in the relevant node's attached documentation. Design validates BPMN structure, semantics, and coverage while resolving ambiguity and before publication; build does not repeat that gate. BPMN test flows here mean end-to-end system tests of the feature's core use cases, not module unit tests. Unit tests remain part of their code modules and need no separate BPMN flow; their behavior follows the documented implementation nodes. Give each E2E flow a bounded objective, named core scenarios, expected results, and terminal pass/fail criteria, optionally under the same root case as the feature. Use valid BPMN start/end events, activities, gateways for major branches, and detailed node documentation. The first activities document and invoke scripted fixture creation with explicit inputs, outputs, readiness criteria, and cleanup/reset ownership. Multiple test flows may share one reusable fixture; document its identity, lifecycle, and isolation or serialization requirements so tests do not race. Keep E2E flows, runners, fixture scripts, and test-only dependencies in separate test packages excluded from production release artifacts and runtime dependency closure; verify the release packaging boundary.
3. Published node-documentation changes automatically trigger comparison of the affected flow and node details with current code and test evidence; build sets or updates the goal that narrows execution. Generate node-linked tasks for the actual gaps, retain evidence for already-satisfied behavior, and then narrow the executable task set to the stated build goal and its required dependencies. Keep unrelated gaps visible as deferred work; do not silently broaden the goal. Only after comparison and goal scoping use the parallel engine to implement dependency-ready tasks with bounded, non-overlapping writes. Serialize dependent or conflicting work, and report unavailable parallel capacity truthfully. Reevaluate affected tasks when the documented flow or code changes.

Design and build are asynchronous. Using design never stops or pauses the running build. A published node-documentation change triggers gap analysis and task reconciliation for that node and its affected dependencies automatically; a fresh build command is not required. Workers continue other valid tasks while changed scopes are evaluated. Build supplies or updates a goal that narrows focus and defines measurable completion and stop conditions; it does not restart a full audit or reset execution. Keep the same session, task identities, and passing evidence. Complete all goal-required outcomes and report completion, then wait for relevant documentation changes or another goal without inventing more work. Stop execution only for an explicit stop request or the goal's stated stop condition; an empty ready queue means wait, not abandon the continuous service. Honor real runtime/host limits and never claim background execution that is unavailable.

Keep verification outcome-driven and finite. Run only the goal's named core E2E scenarios and relevant module checks, reuse passing evidence for unchanged code/fixtures, and finish when the documented criteria pass. Rerun only checks invalidated by a relevant change or needed to diagnose a specific failure. Define finite command timeouts and retry limits in test-node documentation; never loop indefinitely, expand into speculative scenarios, or repeat full suites without new evidence. If a limit is reached, record the failed outcome and exact blocker and continue independent work; do not mark failure as completion. Do not request routine approvals for each node, fixture, test run, retry, or design/build transition already authorized by the goal. Respect actual permission boundaries; consolidate unavoidable approval requests around concrete remaining work.

Optimize for completing the entire stated feature in one build pass: evaluate all nodes in scope, reconcile their gap tasks, and use parallel execution across every dependency-ready node up to actual worker capacity. Continue claiming ready work through implementation, documented tests, and feature integration checks without requesting a separate build instruction for each node. One pass means complete scoped behavior with evidence, not dispatch alone or omitted checks. Return control so the developer can continue design while workers build; do not abandon the remaining scoped queue.

For each node, query its connected graph items and parent hierarchy, including incident edges, predecessor/successor activities, owning process/pool, and relevant parent documentation. Use returned linked context where complete; query missing context through available graph/MCP tools before comparing or authoring. Resolve interfaces, inherited constraints, and dependencies from this context. Context does not authorize changing parent or neighboring behavior outside the stated scope. Cache unchanged context and refresh only affected definitions.

Build asks the developer implementation questions only when gap analysis exposes contrary guidance that cannot be resolved from the published flow, node/parent documentation, explicit request, and repository evidence. State the concrete conflict and ask one focused question; consolidate duplicates across workers. Make routine technical choices autonomously. Missing BPMN coverage returns to design for documentation using the known intent; only design asks about unresolved behavioral ambiguity. An unavailable tool is a reported blocker, not a design interview. Continue independent work while a conflict is resolved.


Read get_live_sessions for this chat’s current session and goal. Add new goals with action:addGoal; use refocusGoal or replaceGoals only for explicitly targeted changes, preserving unrelated goals, running work and evidence; resolve any newly requested scope and bind it with action:start using the SAME chat ID. Do not stop/restart workers merely to change focus or use design. Compare only newly selected or changed scopes, reconcile gap tasks, and let ready documented nodes continue in parallel while other nodes are evaluated. Use the current published node contract and its flow-to-code gap evaluation; diagram-quality findings return to design without blocking defined build work. Never replace node evaluation with broad addGoalTask coding assignments. Goal tasks also require documented behavior; module unit tests follow their implementation nodes. If execution is not already running and the goal authorizes building, call control_live_session action:execute with sessionId and running:true; avoid redundant dispatch. This uses the same operation as Play without requiring web interaction. Never select historical plans, publish tool-call microsteps, or impose a whole-session reevaluation barrier for one changed node.

After execute, read nativeProcessCount and launchDiagnostic in get_live_sessions. If the runtime has started installed native CLI workers, do not launch duplicate implementation workers. Otherwise use the host's native background agents and state-sharing tools to start as many independent implementation workers as available native capacity permits. Set implementation workers to Low thinking (reasoning_effort:"low" or native equivalent); the design/controller session uses High thinking. Give workers the implementationWorkerInstructions returned by get_live_sessions and the current sessionId, a unique workerId, and project identity. Existing workers keep running; avoid duplicate launches. The worker instructions contain the focused claim/code/check/result loop and automatic node/scope task updates.

Keep controller questions connected to chat through supported native notifications/state sharing or a native background monitor of wait_for_live_work/get_live_sessions. Surface each unanswered question as a human-readable prompt in the controller conversation. Use design language: name the affected feature or activity, explain the intended behavior that needs a decision, and ask one focused question with clear choices and their effects when useful. Translate worker jargon; do not make the developer interpret code symbols, task IDs, protocol fields, stack traces, or raw worker output to answer. Keep technical references in supporting context. Order unanswered blockers by downstream impact: ask first about the task holding up the most unique unfinished dependent tasks, including indirect dependents. Preserve the existing order for equal impact. Chat is the primary place to ask and answer blockers; never require editing a refreshing task row. Reuse accepted answers and consolidate duplicate questions. Send the answer using action:answer; this monitor must not claim coding tasks. If the host cannot deliver background notifications, report that limitation and inspect pending questions on each controller interaction; never claim a question reached the phone app merely because it is persisted. Return control to the design chat once agents are launched. Report actual agents started and executing tasks; never wait for all code to finish or claim dispatch means execution. A connected native coordinator handles the same execution request when it originates from Play. Stop uses action:execute with running:false, cooperatively stopping all workers for this session. If the host cannot run background agents, report that specific limitation without inventing execution, requiring a browser click, or configuring a custom cloud API.
"#;

pub const TASK_SKILL: &str = r#"---
name: task
description: Track scoped tasks for documented runtime, deployment, setup, fixture, and test work in the current controller session.
---
Runtime, deployment and test goals may be registered before any feature design exists. Capture their intended outcomes and completion/stop criteria as additive tracked goals in the stable controller session; do not require a diagram, node ID, scope selection, or another build instruction just to register them. Active goals arm continuous execution automatically while preserving an explicit pause. With no published scope, the normal state is waiting for design: retain the goals without inventing implementation requirements, coding tasks, fixture behavior or premature completion. Goals are intent; published design remains the implementation contract.

As design resolves ambiguity and publishes a validated slice, associate its actual canonical nodes/parent scope with the existing goals in that same session. Verified edit_live_design publication already binds affected scopes through action:start; controller scope binding is bookkeeping, not a second user build command, approval or replacement goal. Preview alone must not start gap tasks. Evaluate the new or changed published nodes against source, reconcile only goal-relevant implementation/deployment/test gaps, and let the armed parallel engine claim dependency-ready tasks automatically. Later design/documentation changes repeat this evaluation without resetting goals, valid tasks, running independent work, or passing evidence. Ask only if the relationship between a proposed design slice and the stated goals is materially ambiguous. Do not adopt another chat's scope or implement unrelated published nodes merely because a goal exists. The loop is goals → published design → scoped gap analysis → tasks → parallel implementation/execution → outcome report and design feedback, repeated until each goal's criteria are met. Keep the continuous runtime available while an unpaused active goal is armed, including while waiting for design.

Runtime code, deployment/setup scripts, fixtures, and tests use one documented delivery process. Design describes and validates their major steps, branches, service pools, node details, prerequisites, inputs/configuration, expected outputs, failure outcomes, and execution boundaries before publishing the work. A goal or task is a scope selector, not a substitute for that contract. Module unit tests remain within their documented module activities; standalone E2E and deployment/setup procedures have decomposed BPMN flows. Node documentation identifies the maintained script or test entry point, versioned inputs, target environment, bounded checks and repeatable invocation. Markdown supplements the flow; a single catch-all node cannot hide a deployment or test procedure.

Build compares each published runtime, deployment, or test flow with its implementation, reconciles the actual gaps, scopes work to all active tracked goals, and uses the same dependency-aware parallel engine for all of them. Execute the documented version-controlled entry points and configurations and capture the actual outcomes against their nodes. Do not improvise undocumented deployment commands, live-state edits, one-off repairs, fixture recipes, or test expectations to get past a blocker. When a prerequisite or setup defect causes a failure, document and correct the owning reproducible setup/deployment/fixture script through design and scoped build work, retaining its regression evidence; do not insert a workaround in an unrelated feature or silently mutate the environment. A changed procedure is documented before it is executed. Safe read-only inspection and routine module checks already covered by node acceptance details do not require a diagram node for every tool call. Design owns publication validation; build does not repeat a whole-design gate or stop independent already-defined work. Use real parallel capacity for independent code tasks and independent documented executions, with explicit ownership of files, fixtures, environments and mutable resources; serialize conflicts. Preserve additive goals, valid task IDs, authorization boundaries and passing evidence, avoid redundant approvals, and stop at the documented completion or bounded blocked outcome. Report gaps back to the owning production or procedure design so every delivered result is understandable and reproducible from the complete diagram set and maintained artifacts.

Track build goals as a persistent, listable collection with stable goal IDs and active/completed/replaced status and refocus history. A new build or test goal is additive by default: use control_live_session action:addGoal with sessionId and goal; repeated identical active goals are idempotent. action:open on an existing chat and the legacy action:setGoal also add rather than overwrite. Read action:listGoals or get_live_sessions to list every current goal and its history. Preserve existing build/test goals, running tasks, and passing evidence when adding work; the latest goal is not the only execution boundary. Workers use the union of active context.goals; context.goal is a compatibility summary of those active goals.

Only explicit language such as replace, instead of, stop pursuing, or refocus authorizes changing existing goal scope. Resolve the named target goals first: action:refocusGoal takes one goalId and revised goal text and retains that ID/history; action:replaceGoals takes the explicit goalIds being superseded and a new goal, preserving unrelated active goals and the replaced records. Never guess that adding tests replaces the production build, replace the full goal collection by default, or use setGoal to express a replacement. If wording or target selection leaves materially unclear whether the developer intends addition, replacement, or refocus, ask one concise question before changing existing goals; clear additive requests need no confirmation and independent work continues. Mark only the evidenced finished goal with action:completeGoal, retaining its record and required test report; other goals continue. Refocus/replacement does not erase task history or imply that unfinished or superseded work passed.

Every test-execution goal must deliver a developer-facing test report, including failed, partial, or blocked runs. The controller aggregates worker evidence and presents the report in the developer conversation, with a link to any saved report artifact; internal logs, persisted evidence, or a dispatch acknowledgement alone are not delivery. Include the tested feature and goal, production/test revisions, environment and fixture identity/version, actual commands, and a scenario table showing objective, expected outcome, observed outcome, passed/failed/blocked/not-run verdict, and evidence references. Preserve first-failure and rerun history; do not expose secrets or dump full tool output. A run with no observed gaps must state the tested scope and coverage limits, not claim the entire system is correct.

Include a distinct gaps and design-feedback section. Give each finding a stable report-local ID, readable test scenario and production node/pool/parent-feature links, expected versus observed behavior, reproducible evidence, impact on the stated goal, and a concrete recommendation or unresolved design decision. Distinguish production implementation gaps, production design ambiguity/conflicts or missing flow coverage, and fixture/runner/environment issues. Provide a concise handoff the developer can supply to design, retaining the finding IDs and evidence links; sponsor findings should point to the relevant birth activities and storage findings to the relevant memory/storage activities. Report gaps without inventing answers or silently changing the production design or test expectations. Design consumes this report through its normal ambiguity resolution, diagram expansion and validation workflow, and publishes authorized corrections; those corrections trigger gap/task reevaluation. A bounded test run can finish with a failing or blocked report without claiming feature completion. Deliver the report rather than indefinitely pursuing all reported fixes or automatically expanding test scope.

Test packages are buildable and executable software. A test build goal may explicitly require compiling the tests, preparing the documented fixtures, and executing the named scenarios; compilation alone does not satisfy an execution goal. Run an explicitly requested fresh test execution even when older passing evidence exists, within the documented environment, permissions, timeouts and retry limits. For E2E system tests, use the designed core-use-case BPMN flow and separate test package; module unit tests remain with their production modules. Record each scenario's objective, fixture identity/version, tested production revision, actual command, expected versus observed result, and terminal outcome (passed, failed, or blocked/not run). A missing fixture or unavailable environment is a concrete blocked outcome, never a pass or a reason for an unbounded retry loop.

Test execution feeds the production design/build loop. Link each test scenario and finding to the tested production activities, parent feature, interfaces and pools, not only to the test node. If observed production code deviates from an unambiguous published contract, reconcile a focused implementation gap task against that production node and retain the failing evidence. If results reveal missing, ambiguous, or contrary expected behavior, record evidence-backed design guidance for the production feature and let design resolve ambiguity, expand/validate the diagrams, and publish the correction; do not silently rewrite expectations or infer new production behavior from a failing assertion. Fixture or runner defects remain scoped to their own test nodes unless evidence identifies a production defect. Findings are actionable guidance, not automatic user questions: ask only when a material design choice or unresolved contrary guidance needs the developer. Published production-documentation changes trigger affected gap analysis and task reconciliation asynchronously; keep independent work running. Reexecute only scenarios invalidated by the resulting implementation, fixture, or contract change, and finish the test goal at its named outcomes. For example, sponsor-test outcomes can guide Sponsor Birth design, and storage-test outcomes can guide memory/storage design, preserving the scenario-to-feature links and original evidence. An execute-tests goal authorizes its normal bounded test commands without routine per-command approvals; it does not override an existing explicit live-operation gate.

Diagram validation and expansion belong to design's ambiguity evaluation and publication workflow. Build consumes the current published contract, compares code against it, reconciles goal-scoped tasks, and continues parallel execution; it does not revalidate diagram completeness or require a design-quality approval before each task. If gap analysis exposes missing behavior, contrary guidance, or a legacy diagram-quality issue, send a focused finding to design for repair without pausing the build, discarding valid work, or withholding already-defined tasks solely because of diagram quality. Continue to implement the explicit published behavior; do not invent undocumented behavior. Published design corrections asynchronously reevaluate affected task scopes. Keep implementation and core E2E evidence traceable to their published diagrams and nodes. A build goal narrows continuous execution; it does not introduce another diagram-validation gate.

Read get_live_sessions and use the current chat's one session and goal. If needed, create it with control_live_session action:open and a concrete goal. Use action:addGoalTask with sessionId, a specific scopeOfChange, a concise description, optional systemRefs, and dependsOn (empty arrays when unused). Repeating the same goal scope updates its existing task ID; distinct changes create distinct tasks. For schematic projects, document the intended work in a valid published BPMN flow before implementation, including deployment and E2E system tests, and reference its activity nodes in the task details. Module unit tests belong to the documented implementation nodes and need no separate BPMN test flow. Use design for missing flow coverage; never invent bookkeeping-only nodes or use a goal task to bypass documented behavior. Represent real systems as named BPMN pools; optionally link a task to those pools so its worker receives their attached Markdown configuration as context. Do not generate pools or business design merely to satisfy task bookkeeping. Design-linked implementation continues to use canonical node plus scope-of-change identity. Show the added task in normal language. Running background agents pick it up automatically; task does not create a plan, launch an approval flow, or stop unrelated workers.
"#;

pub const IMPLEMENTATION_WORKER_INSTRUCTIONS: &str =
    include_str!("../assets/skills/live-worker.md");

const PRE_AUTOMATIC_VERSION_PLAN_SKILL: &str =
    include_str!("../assets/skills/plan-explicit-version.md");

const PRE_DISPLAY_BUILD_SKILL: &str = include_str!("../assets/skills/build-queue-v3.md");

const PRE_SELECTION_BUILD_SKILL: &str = include_str!("../assets/skills/build-steps-v2.md");

const PRE_STEP_BUILD_SKILL: &str = include_str!("../assets/skills/build-control-v1.md");

fn write_managed(path: &Path, content: &str, legacy: &[&str]) -> Result<()> {
    if path.is_file() {
        let current = fs::read_to_string(path)?;
        if current != content && !legacy.contains(&current.as_str()) {
            let obsolete = [
                "create_build_plan",
                "claim_next_build_item",
                "versioned plan",
                "statusModificationPermissions",
            ]
            .iter()
            .find(|needle| current.contains(**needle));
            if let Some(needle) = obsolete {
                return Err(Error::Message(format!(
                    "customized delivery guidance {} conflicts with live sessions: contains {needle}; remove obsolete guidance or restore the managed adapter",
                    path.display()
                )));
            }
            eprintln!(
                "preserved locally modified managed adapter {}",
                path.display()
            );
            return Ok(());
        }
    }
    fs::create_dir_all(path.parent().unwrap())?;
    if path.is_file() && fs::read_to_string(path)? != content {
        let backup = path.with_extension("pre-live.bak");
        if !backup.exists() {
            fs::copy(path, backup)?;
        }
    }
    fs::write(path, content)?;
    Ok(())
}

fn remove_legacy_graph(path: &Path) -> Result<()> {
    if path.is_file() && fs::read_to_string(path)? == LEGACY_GRAPH_SKILL {
        fs::remove_file(path)?;
        if let Some(parent) = path.parent()
            && parent.file_name().and_then(|value| value.to_str()) == Some("graph")
        {
            let _ = fs::remove_dir(parent);
        }
    } else if path.exists() {
        eprintln!(
            "preserved locally modified legacy graph adapter {}",
            path.display()
        );
    }
    Ok(())
}

pub fn install_skill_adapters(project: &Path) -> Result<()> {
    for (root, filename) in [
        (project.join(".codex/skills"), "SKILL.md"),
        (project.join(".claude/commands"), "md"),
    ] {
        for (name, content, legacy) in [
            (
                "task",
                TASK_SKILL,
                &[
                    include_str!("../assets/skills/task-before-goal-first.md"),
                    include_str!("../assets/skills/task-before-uniform-delivery.md"),
                    include_str!("../assets/skills/task-before-additive-goals.md"),
                    include_str!("../assets/skills/task-before-test-reports.md"),
                    include_str!("../assets/skills/task-before-test-feedback.md"),
                    include_str!("../assets/skills/task-before-design-quality-gate.md"),
                    include_str!("../assets/skills/task-before-complete-diagrams.md"),
                    include_str!("../assets/skills/task-before-continuous-goals.md"),
                    include_str!("../assets/skills/task-before-bpmn-contract.md"),
                ][..],
            ),
            (
                "design",
                DESIGN_SKILL,
                &[
                    include_str!("../assets/skills/design-before-collaboration-layout.md"),
                    include_str!("../assets/skills/design-before-automatic-bpmn-layout.md"),
                    include_str!("../assets/skills/design-before-default-bpmn-layout.md"),
                    include_str!("../assets/skills/design-before-goal-first.md"),
                    include_str!("../assets/skills/design-before-uniform-delivery.md"),
                    include_str!("../assets/skills/design-before-additive-goals.md"),
                    include_str!("../assets/skills/design-before-test-reports.md"),
                    include_str!("../assets/skills/design-before-test-feedback.md"),
                    include_str!("../assets/skills/design-before-design-quality-gate.md"),
                    include_str!("../assets/skills/design-before-complete-diagrams.md"),
                    include_str!("../assets/skills/design-before-continuous-goals.md"),
                    include_str!("../assets/skills/design-before-fast-feature-pass.md"),
                    include_str!("../assets/skills/design-before-bpmn-contract.md"),
                    include_str!("../assets/skills/design-before-scope-ownership.md"),
                    include_str!("../assets/skills/pre-live-design.md"),
                    LEGACY_DESIGN_SKILL,
                    include_str!("../assets/skills/design-before-mcp-verification.md"),
                    include_str!("../assets/skills/design-before-chat-plans.md"),
                    include_str!("../assets/skills/design-before-live-plan.md"),
                    include_str!("../assets/skills/design-with-live-plan-v1.md"),
                ][..],
            ),
            (
                "plan",
                PLAN_SKILL,
                &[
                    include_str!("../assets/skills/pre-live-plan.md"),
                    include_str!("../assets/skills/plan-before-chat-plans.md"),
                    include_str!("../assets/skills/plan-before-safe-draft.md"),
                    LEGACY_PLAN_SKILL,
                    PRE_PERMISSION_PLAN_SKILL,
                    PRE_AUTOMATIC_VERSION_PLAN_SKILL,
                ][..],
            ),
            (
                "build",
                BUILD_SKILL,
                &[
                    include_str!("../assets/skills/build-before-readable-blockers.md"),
                    include_str!("../assets/skills/build-before-goal-first.md"),
                    include_str!("../assets/skills/build-before-uniform-delivery.md"),
                    include_str!("../assets/skills/build-before-additive-goals.md"),
                    include_str!("../assets/skills/build-before-test-reports.md"),
                    include_str!("../assets/skills/build-before-test-feedback.md"),
                    include_str!("../assets/skills/build-before-design-quality-gate.md"),
                    include_str!("../assets/skills/build-before-complete-diagrams.md"),
                    include_str!("../assets/skills/build-before-continuous-goals.md"),
                    include_str!("../assets/skills/build-before-fast-feature-pass.md"),
                    include_str!("../assets/skills/build-before-bpmn-contract.md"),
                    include_str!("../assets/skills/build-before-scope-ownership.md"),
                    include_str!("../assets/skills/pre-live-build.md"),
                    include_str!("../assets/skills/build-before-chat-plans.md"),
                    include_str!("../assets/skills/build-before-safe-draft.md"),
                    LEGACY_BUILD_SKILL,
                    PRE_PERMISSION_BUILD_SKILL,
                    PRE_CONTROL_BUILD_SKILL,
                    PRE_STEP_BUILD_SKILL,
                    PRE_SELECTION_BUILD_SKILL,
                    include_str!("../assets/skills/build-outcome-titles-v3.md"),
                    PRE_DISPLAY_BUILD_SKILL,
                    include_str!("../assets/skills/build-before-live-plan.md"),
                    include_str!("../assets/skills/build-schematic-names-v3.md"),
                ][..],
            ),
        ] {
            let path = if filename == "SKILL.md" {
                root.join(name).join(filename)
            } else {
                root.join(format!("{name}.{filename}"))
            };
            write_managed(&path, content, legacy)?;
        }
        let graph_path = if filename == "SKILL.md" {
            root.join("graph").join(filename)
        } else {
            root.join(format!("graph.{filename}"))
        };
        remove_legacy_graph(&graph_path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_the_same_small_workflow_for_codex_and_claude() {
        let directory = tempfile::tempdir().unwrap();
        install_skill_adapters(directory.path()).unwrap();

        for (name, expected) in [
            ("design", DESIGN_SKILL),
            ("plan", PLAN_SKILL),
            ("build", BUILD_SKILL),
        ] {
            assert_eq!(
                fs::read_to_string(
                    directory
                        .path()
                        .join(".codex/skills")
                        .join(name)
                        .join("SKILL.md")
                )
                .unwrap(),
                expected
            );
            assert_eq!(
                fs::read_to_string(
                    directory
                        .path()
                        .join(".claude/commands")
                        .join(format!("{name}.md"))
                )
                .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn upgrades_design_to_required_automatic_bpmn_layout_for_both_hosts() {
        for prior in [
            include_str!("../assets/skills/design-before-collaboration-layout.md"),
            include_str!("../assets/skills/design-before-automatic-bpmn-layout.md"),
            include_str!("../assets/skills/design-before-default-bpmn-layout.md"),
        ] {
            let directory = tempfile::tempdir().unwrap();
            for relative in [
                ".codex/skills/design/SKILL.md",
                ".claude/commands/design.md",
            ] {
                let path = directory.path().join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, prior).unwrap();
            }
            install_skill_adapters(directory.path()).unwrap();
            for relative in [
                ".codex/skills/design/SKILL.md",
                ".claude/commands/design.md",
            ] {
                let path = directory.path().join(relative);
                assert_eq!(fs::read_to_string(&path).unwrap(), DESIGN_SKILL);
                fs::write(&path, "My customized design instructions.").unwrap();
            }
            install_skill_adapters(directory.path()).unwrap();
            assert_eq!(
                fs::read_to_string(directory.path().join(".codex/skills/design/SKILL.md")).unwrap(),
                "My customized design instructions."
            );
        }
    }

    #[test]
    fn upgrade_refreshes_the_previous_plan_adapter() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(".codex/skills/plan/SKILL.md");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, LEGACY_PLAN_SKILL).unwrap();
        install_skill_adapters(directory.path()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), PLAN_SKILL);
    }

    #[test]
    fn upgrades_pre_permission_adapters_for_both_hosts_and_preserves_customizations() {
        let directory = tempfile::tempdir().unwrap();
        for (path, prior) in [
            (".codex/skills/plan/SKILL.md", PRE_PERMISSION_PLAN_SKILL),
            (".codex/skills/build/SKILL.md", PRE_PERMISSION_BUILD_SKILL),
            (".claude/commands/plan.md", PRE_PERMISSION_PLAN_SKILL),
            (".claude/commands/build.md", PRE_PERMISSION_BUILD_SKILL),
        ] {
            let path = directory.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, prior).unwrap();
        }
        install_skill_adapters(directory.path()).unwrap();
        for prefix in [".codex/skills", ".claude/commands"] {
            for (name, content) in [("plan", PLAN_SKILL), ("build", BUILD_SKILL)] {
                let path = if prefix.contains("codex") {
                    format!("{prefix}/{name}/SKILL.md")
                } else {
                    format!("{prefix}/{name}.md")
                };
                let path = directory.path().join(path);
                assert_eq!(fs::read_to_string(&path).unwrap(), content);
                fs::write(&path, "my customized workflow").unwrap();
                install_skill_adapters(directory.path()).unwrap();
                assert_eq!(fs::read_to_string(path).unwrap(), "my customized workflow");
            }
        }
        for content in [PLAN_SKILL, BUILD_SKILL] {
            assert!(content.contains("control_live_session"));
            assert!(!content.contains("statusModificationPermissions"));
        }
    }

    #[test]
    fn design_skill_is_chat_first_and_minimal() {
        for required in [
            "edit_live_design",
            "get_live_node_definition",
            "liveModelVerified:true",
            "there is no direct-edit exception",
            "apply:false",
            "apply:true",
            "node names",
            "High thinking",
            "Low thinking",
            "No developer action in the web app",
        ] {
            assert!(DESIGN_SKILL.contains(required), "missing {required}");
        }
        assert!(!DESIGN_SKILL.contains("create_build_plan"));
    }

    #[test]
    fn build_launches_low_thinking_background_agents_like_play() {
        for required in [
            "action:execute",
            "running:true",
            "background agents",
            "Low thinking",
            "same operation as Play",
            "Return control",
        ] {
            assert!(BUILD_SKILL.contains(required), "missing {required}");
        }
        for obsolete in [
            "create_build_plan",
            "claim_next_build_item",
            "publishSteps",
            "beginFinalization",
        ] {
            assert!(!BUILD_SKILL.contains(obsolete));
        }
        assert!(IMPLEMENTATION_WORKER_INSTRUCTIONS.contains("reconcileTasks"));
    }

    #[test]
    fn upgrade_removes_only_an_unmodified_legacy_graph_adapter() {
        let directory = tempfile::tempdir().unwrap();
        let legacy = directory.path().join(".codex/skills/graph/SKILL.md");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(&legacy, LEGACY_GRAPH_SKILL).unwrap();
        let modified = directory.path().join(".claude/commands/graph.md");
        fs::create_dir_all(modified.parent().unwrap()).unwrap();
        fs::write(&modified, "local graph instructions").unwrap();
        install_skill_adapters(directory.path()).unwrap();
        assert!(!legacy.exists());
        assert_eq!(
            fs::read_to_string(modified).unwrap(),
            "local graph instructions"
        );
    }
    #[test]
    fn upgrades_schematic_names_to_completion_status_adapters() {
        let directory = tempfile::tempdir().unwrap();
        for relative in [".codex/skills/build/SKILL.md", ".claude/commands/build.md"] {
            let path = directory.path().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                path,
                include_str!("../assets/skills/build-schematic-names-v3.md"),
            )
            .unwrap();
        }
        install_skill_adapters(directory.path()).unwrap();
        for relative in [".codex/skills/build/SKILL.md", ".claude/commands/build.md"] {
            assert_eq!(
                fs::read_to_string(directory.path().join(relative)).unwrap(),
                BUILD_SKILL
            );
        }
        assert!(IMPLEMENTATION_WORKER_INSTRUCTIONS.contains("node closes automatically"));
        assert!(!BUILD_SKILL.contains("statusModificationPermissions"));
        assert!(!BUILD_SKILL.contains("publishSteps"));
    }

    #[test]
    fn upgrades_outcome_titles_to_schematic_grounded_adapters() {
        let directory = tempfile::tempdir().unwrap();
        for relative in [".codex/skills/build/SKILL.md", ".claude/commands/build.md"] {
            let path = directory.path().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                &path,
                include_str!("../assets/skills/build-outcome-titles-v3.md"),
            )
            .unwrap();
        }
        install_skill_adapters(directory.path()).unwrap();
        for relative in [".codex/skills/build/SKILL.md", ".claude/commands/build.md"] {
            assert_eq!(
                fs::read_to_string(directory.path().join(relative)).unwrap(),
                BUILD_SKILL
            );
        }
        assert!(IMPLEMENTATION_WORKER_INSTRUCTIONS.contains("scope of change"));
        assert!(IMPLEMENTATION_WORKER_INSTRUCTIONS.contains("linked context"));
    }

    #[test]
    fn upgrades_unmodified_control_v1_adapters_for_both_hosts() {
        let directory = tempfile::tempdir().unwrap();
        for path in [".codex/skills/build/SKILL.md", ".claude/commands/build.md"] {
            let path = directory.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, PRE_STEP_BUILD_SKILL).unwrap();
        }
        install_skill_adapters(directory.path()).unwrap();
        for path in [".codex/skills/build/SKILL.md", ".claude/commands/build.md"] {
            assert_eq!(
                fs::read_to_string(directory.path().join(path)).unwrap(),
                BUILD_SKILL
            );
        }
        assert!(PRE_STEP_BUILD_SKILL.contains("controlProtocol: \"1.0\""));
        assert!(BUILD_SKILL.contains("control_live_session"));
    }

    #[test]
    fn worker_yields_questions_and_updates_scopes_without_design_gates() {
        for required in [
            "action:ask",
            "action:answer",
            "another ready task",
            "reconcileTasks",
            "No mandatory microsteps",
            "Low thinking",
        ] {
            assert!(
                IMPLEMENTATION_WORKER_INSTRUCTIONS.contains(required),
                "missing {required}"
            );
        }
    }
    #[test]
    fn upgrades_unmodified_pre_chat_adapters_for_both_hosts() {
        let directory = tempfile::tempdir().unwrap();
        let old = [
            (
                "design",
                include_str!("../assets/skills/design-before-mcp-verification.md"),
                DESIGN_SKILL,
            ),
            (
                "design",
                include_str!("../assets/skills/design-before-chat-plans.md"),
                DESIGN_SKILL,
            ),
            (
                "plan",
                include_str!("../assets/skills/plan-before-chat-plans.md"),
                PLAN_SKILL,
            ),
            (
                "build",
                include_str!("../assets/skills/build-before-chat-plans.md"),
                BUILD_SKILL,
            ),
        ];
        for (name, previous, _) in old {
            for relative in [
                format!(".codex/skills/{name}/SKILL.md"),
                format!(".claude/commands/{name}.md"),
            ] {
                let path = directory.path().join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, previous).unwrap();
            }
        }
        install_skill_adapters(directory.path()).unwrap();
        for (name, _, current) in old {
            for relative in [
                format!(".codex/skills/{name}/SKILL.md"),
                format!(".claude/commands/{name}.md"),
            ] {
                assert_eq!(
                    fs::read_to_string(directory.path().join(relative)).unwrap(),
                    current
                );
            }
            assert!(current.contains("get_live_sessions"));
        }
    }
}
