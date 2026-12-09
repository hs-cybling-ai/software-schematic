## Purpose

Give developers durable, schematic-linked visibility and control over scoped build execution so agents deliver verified MVP behavior before pursuing optional refinements.

## ADDED Requirements

### Requirement: Visible plan and task progress
The editor SHALL display a selectable plan with scope, version, ordered tasks, dependencies, enabled state, minimum acceptance criteria, exclusions, execution state, active duration, last worker contact, and evidence. Pending, running, completed, failed, blocked, stale, and disabled work SHALL be distinguishable through text or icons as well as color. Refreshes SHALL preserve panel selection and disclosure state and SHALL expose unavailable or disconnected runtime state without manufacturing progress. Execution indicators SHALL remain separate from schematic business statuses.

#### Scenario: Worker completes a task
- **WHEN** the runtime commits a task completion with evidence
- **THEN** the panel shows that task as completed and distinguishes it from the next running task on the next successful refresh

#### Scenario: Worker stops reporting
- **WHEN** the worker's contact becomes outdated under the runtime's declared heartbeat interval
- **THEN** the panel shows its last contact and unknown or disconnected execution status without implying ongoing progress

### Requirement: Task and schematic navigation
Every implementation task SHALL retain stable links to its primary schematic entity and applicable child entities. Clicking the task SHALL reveal, select, and center its primary target in the correct diagram; clicking a child link SHALL reveal that exact child, including across compositions. Selecting a schematic entity SHALL highlight its linked tasks. Missing targets SHALL display an unresolved-link diagnostic without choosing a similarly named entity. Navigation and execution controls SHALL be independently keyboard operable.

#### Scenario: Task links to a nested child
- **WHEN** the developer clicks a child link in a different composed diagram
- **THEN** the editor opens or activates that diagram and selects and centers the linked element

#### Scenario: Target no longer exists
- **WHEN** a task's saved entity cannot be resolved
- **THEN** the editor reports the missing target and preserves the current diagram selection

### Requirement: Acknowledged cooperative pause and resume
The runtime SHALL accept revision-checked pause and resume commands and persist them before acknowledgment. A pause request SHALL immediately prevent new claims; an active adapter SHALL observe it at its next bounded checkpoint, retain partial evidence, and acknowledge a safe checkpoint before the UI reports paused. Both Codex and Claude build adapters SHALL check controls before bounded implementation actions, before and after checks or long-running calls, and before publication or completion. Resume SHALL validate scope and use normal claim arbitration. Controls SHALL NOT promise immediate termination of an already-running external command.

#### Scenario: Pause is requested during active work
- **WHEN** the developer requests pause while a task is claimed
- **THEN** the panel shows pause requested until the adapter checkpoints and acknowledges it, and no additional task is claimed

#### Scenario: Worker does not acknowledge
- **WHEN** a pause request is durable but its worker is unreachable
- **THEN** the panel continues to show the outstanding request with last contact rather than claiming the run is paused

#### Scenario: Paused runtime restarts
- **WHEN** the runtime restarts with an acknowledged pause or pending pause request
- **THEN** it preserves that control state and requires explicit resume and a valid claim before further execution

#### Scenario: Scope changed while paused
- **WHEN** the developer resumes a plan whose captured scope is stale
- **THEN** the runtime rejects continuation and reports that replanning is required

### Requirement: Task toggles preserve dependency and permission integrity
The developer SHALL be able to enable or disable incomplete tasks without rewriting immutable plan scope or erasing evidence. Disabled incomplete prerequisites SHALL block dependent tasks. Disabling active work SHALL request a safe cooperative checkpoint and leave it incomplete. Re-enabling SHALL restore eligibility only when dependencies, scope, and existing modification permissions permit. Completed tasks SHALL retain completion evidence and SHALL expose no enabled-state mutation. Disabled work SHALL NOT count as completed, and a plan SHALL NOT be reported complete while required work is unfinished.

#### Scenario: Prerequisite is disabled
- **WHEN** an incomplete prerequisite is toggled off
- **THEN** its dependent tasks remain blocked with a dependency explanation and the prerequisite is not marked complete

#### Scenario: Active task is disabled
- **WHEN** the developer toggles off the current task
- **THEN** the adapter checkpoints at the next control boundary, preserves partial evidence, and releases it as disabled incomplete work before another eligible task is claimed

#### Scenario: All unfinished tasks are disabled
- **WHEN** no enabled dependency-ready task remains
- **THEN** the UI shows no enabled work or the blocking dependencies and does not report plan completion

#### Scenario: Protected task is enabled
- **WHEN** a developer enables a task targeting permission-required open behavior or locked behavior
- **THEN** enabling grants no modification permission and the runtime preserves its existing permission checks and locked exclusions

### Requirement: Verified MVP handoff limits drift
Each executable task SHALL have a bounded minimum behavior, acceptance checks, and exclusions before execution. The UI SHALL offer “Finish MVP and move on” for active work and show its acknowledgment. On receipt the adapter SHALL stop adding optional features, finish and verify the authorized baseline, record evidence and required contracts, then advance to the next enabled dependency-ready task. Failed baseline verification SHALL block or fail the task rather than marking it complete. Optional ideas SHALL remain non-executable notes until explicit replanning authorizes them.

#### Scenario: Developer stops replay scope drift
- **WHEN** replay is outside the task's authorized baseline and the developer requests MVP handoff
- **THEN** the adapter stops pursuing replay, completes and checks the base functionality, records optional follow-up notes, and advances only after required completion evidence succeeds

#### Scenario: Base functionality is incomplete
- **WHEN** MVP handoff is requested but a required acceptance check fails
- **THEN** the task remains incomplete with the failed check or implementation question visible and no fabricated completion evidence

### Requirement: Node-linked implementation questions
Build adapters SHALL publish bounded implementation questions with plan, task, affected-entity links, blocking status, and response state. The UI SHALL highlight unresolved questions on their tasks and affected schematic nodes and SHALL allow the developer to answer them. Blocking questions SHALL checkpoint and block the affected task until its answer is durably observed; unrelated eligible work SHALL remain schedulable after safe release of the claim. Nonblocking questions SHALL remain visible without stopping execution. Answers SHALL NOT silently expand scope or override modification permissions.

#### Scenario: Question requires a developer decision
- **WHEN** the adapter publishes a blocking question for a task's child node
- **THEN** both the task and child show the question, that task checkpoints, and its continuation waits for a durable answer

#### Scenario: Developer answers a question
- **WHEN** a valid answer is committed against the current question revision
- **THEN** the adapter can retrieve and acknowledge the answer before continuing the affected task

#### Scenario: Answer requests a new capability
- **WHEN** an answer would add behavior outside the captured scope
- **THEN** the runtime requires explicit replanning and does not treat the answer as execution authority

### Requirement: Correlated execution events and safe concurrent controls
The runtime SHALL expose a bounded, paginated task timeline correlating claims, checkpoints, controls, questions, answers, checks, contracts, and completion by project, plan, task, and affected entity. Each accepted mutation SHALL atomically persist its state, monotonic revision, and event. Stale mutations SHALL return current state without overwriting another client's changes. Timeline entries SHALL link to relevant nodes and verification evidence and SHALL exclude credentials, reasoning transcripts, and full tool-output capture. Adapters lacking control support SHALL be refused new claims with actionable upgrade guidance.

#### Scenario: Two tabs submit conflicting controls
- **WHEN** two commands use the same expected revision and the first commits
- **THEN** the second receives a conflict and current state, and only the accepted mutation has an applied event

#### Scenario: Developer investigates task activity
- **WHEN** the developer expands a task's execution history
- **THEN** the UI shows ordered correlated events with node and evidence links and supports loading bounded additional pages

#### Scenario: Old adapter attempts execution
- **WHEN** an adapter cannot honor the control protocol
- **THEN** the runtime refuses its claim and identifies the required adapter upgrade

### Requirement: Safe draft creation before execution
Every new plan SHALL be persisted paused with every task disabled before becoming visible or claimable. The developer SHALL explicitly select enabled tasks and activate the plan through revision-checked controls. Repeating plan creation SHALL NOT resume a paused plan. Existing scheduling, dependency, and permission checks SHALL continue to apply.

#### Scenario: Stage only a grant fix
- **WHEN** a plan containing a grant fix and unrelated linked tasks is created
- **THEN** every task is durably disabled and claims are refused before and after restart
- **WHEN** only the grant fix is enabled while paused
- **THEN** all claims remain refused until explicit activation
- **WHEN** the plan is explicitly resumed
- **THEN** only enabled dependency-ready tasks can be claimed and unrelated tasks remain disabled

#### Scenario: Reopen a draft
- **WHEN** a client repeats creation of an unchanged paused plan
- **THEN** the same record is returned without changing its revision or execution controls
