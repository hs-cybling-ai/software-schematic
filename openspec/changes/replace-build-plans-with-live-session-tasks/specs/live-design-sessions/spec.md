## Purpose

Make saved design changes drive one continuously updated task set per chat, with concurrent local and remote implementation and proportional verification.

## ADDED Requirements

### Requirement: Single live task set per chat
The runtime SHALL maintain exactly one durable goal-driven controller session per project and chat identity. A session SHALL be usable before design scope exists. Play and conversational requests SHALL add authorized scope and reconcile the same task set without semantic versions or executable history selection. A drained running session SHALL wait for further work.

#### Scenario: Repeated build requests
- **WHEN** the same chat starts another authorized diagram scope
- **THEN** the existing session gains tasks without creating another plan or task set

#### Scenario: Queue drains
- **WHEN** all current ready work finishes
- **THEN** the session waits and resumes automatically when new authorized tasks arrive

#### Scenario: Historical version requested
- **WHEN** a client requests execution of legacy version 1.0.4
- **THEN** the runtime rejects historical activation and offers the current session

### Requirement: Incremental node-linked reconciliation
Every design implementation task SHALL be uniquely identified by its canonical node and specific scope of change, not its attempt, chat, or design revision. A node SHALL support multiple distinct scopes of change. Every node update SHALL evaluate all associated tasks: valid tasks SHALL retain their IDs and running/completed work; invalid tasks SHALL be cancelled and removed from the active list; missing scopes SHALL become new tasks. Separate evaluation work SHALL NOT replace valid implementation tasks. A closed-to-open transition and every saved authored node-design or implementation-Markdown update, including design-skill changes, SHALL open the node and trigger idempotent evaluation of its current generation against implementation details, relevant linked nodes, and existing behavior. Evaluation SHALL add, revise, cancel, or reopen only affected work and true interface dependents. Historical evidence SHALL retain its original revision.

#### Scenario: Additional documented behavior
- **WHEN** the design skill saves added behavior on a closed node
- **THEN** the node becomes open/green, is evaluated, and gains only necessary incremental tasks in the same session

#### Scenario: Node removed
- **WHEN** a target node is deleted
- **THEN** its pending work disappears, its current attempt loses result authority, and cancelled history remains without automatically deleting source code

#### Scenario: Presentation change
- **WHEN** a saved design edit changes only a label or formatting
- **THEN** the node is reopened and evaluated, then closed without coding work if current behavior is satisfied

#### Scenario: Unrelated edit
- **WHEN** one node changes while independent tasks run
- **THEN** only affected work is reconciled and other workers continue

#### Scenario: Runtime publishes status
- **WHEN** completion updates lifecycle status, generated evidence, or an image
- **THEN** the node is not reopened by that automatic publication

### Requirement: Continuous concurrent execution
The system SHALL automatically dispatch multiple dependency-ready tasks to available code-writing workers while a session is running. It SHALL support at least two simultaneous independent attempts and a configurable concurrency limit. Independent tasks within one BPMN pool SHALL be eligible for concurrency. A blocked task SHALL NOT stop unrelated ready work.

#### Scenario: Two workers available
- **WHEN** two independent authorized tasks are ready and capacity permits
- **THEN** both execute code-writing attempts concurrently without another user prompt

#### Scenario: One task blocked
- **WHEN** a task lacks a concrete required design decision
- **THEN** the task displays that blocker and independent work continues

#### Scenario: Dependency pending
- **WHEN** a task depends on unfinished behavior
- **THEN** it remains pending until the dependency is integrated

#### Scenario: No worker available
- **WHEN** the queue has ready tasks but providers cannot execute
- **THEN** the UI shows unavailable capacity or dispatch errors and does not label tasks running

### Requirement: Remote Codex and Dot workers
The design/build workflow SHALL support normal Codex and Dot use, including remote Codex phone-app conversations, through the existing project MCP and host-native execution/state-sharing features. Developer action in the web app SHALL NOT be required. The developer SHALL be able to propose design updates in chat, see a design-language change summary, authorize updates, answer questions, and inspect actual executing tasks there. The system SHALL NOT require a custom provider cloud API or code-delivery service. Host concurrency limitations SHALL be reported truthfully.

#### Scenario: Remote concurrent implementation
- **WHEN** native Codex or Dot workers accept independent tasks through the project tools
- **THEN** they can execute concurrently and report current task state in chat without web-app interaction

#### Scenario: Disconnected provider
- **WHEN** a host reconnects after interruption
- **THEN** it reads the same durable task and attempt state without duplicating current work

#### Scenario: Unauthorized result
- **WHEN** a result does not match the current project and task attempt
- **THEN** it is rejected without completing work

#### Scenario: Chat-only design update
- **WHEN** a remote developer authorizes proposed diagram changes in chat and no browser is registered
- **THEN** typed headless operations save the changes, report a design-language summary, and open affected nodes for evaluation without requiring a web approval or Play

### Requirement: Current attempt authority and isolated integration
Claims SHALL use revision preconditions, durable leases, and idempotent attempt identity. Concurrent writers SHALL use native isolated source contexts when available or coordinate shared files through the host. Result acceptance SHALL require current task authority and source provenance; conflicting integration SHALL affect only the relevant tasks through native host source tools. Expired or cancelled attempts SHALL lose result authority before reassignment. Pause SHALL stop new dispatch immediately and expose pending worker acknowledgements truthfully.

#### Scenario: Node changes during coding
- **WHEN** a task changes while its worker is authoring
- **THEN** associated task scopes are evaluated, valid attempts retain their IDs and continue against the current generation, invalid attempts lose result authority, and independent workers continue

#### Scenario: Concurrent results
- **WHEN** two independent results are ready
- **THEN** both integrate without overwriting current source and each completes only after relevant integration checks

#### Scenario: Conflicting results
- **WHEN** a result conflicts with current source
- **THEN** only the affected task enters reconciliation while independent results continue

#### Scenario: Runtime restarts
- **WHEN** attempts were running before restart
- **THEN** the runtime reconnects or revokes their leases before reassigning them and retains completed evidence

#### Scenario: Pause requested
- **WHEN** a remote command is still executing when pause is requested
- **THEN** new dispatch stops and the UI shows cancellation or pause pending until worker acknowledgement

### Requirement: Narrow implementation and proportional checks
Workers SHALL implement exactly the designed behavior with minimal documentation and the smallest working code, prioritizing its happy path. They SHALL NOT add unmodeled features, complexity, persistence, failure flows, retries, or application hardening. They SHALL run checks relevant to changed behavior. Mandatory microstep publishing, per-action authority rereads, whole-session finalization, and unconditional per-edge documentation SHALL NOT gate routine coding. Checks SHALL be repeated only for changed inputs, failures, or relevant integration risk. Necessary interface documentation SHALL describe implemented behavior and node/task provenance.

#### Scenario: Routine function task
- **WHEN** a bounded function implementation is ready
- **THEN** the worker reads focused context, writes code, checks the change, submits evidence, and continues without a separate planning or validation phase

#### Scenario: Shared interface changed
- **WHEN** an implemented change affects consumers
- **THEN** affected integration checks and useful contract documentation are updated without rerunning unrelated checks

### Requirement: Selected boundaries and modification permissions
Session scope SHALL preserve selected boundaries and downward compositions, deduplicate descendants, and terminate cycles without expanding into ancestors or sibling services. Open nodes SHALL express evaluation and implementation intent within that boundary without an extra per-node permission prompt. Closed linked nodes SHALL remain readable context and SHALL NOT be evaluated or assigned tasks unless opened or their own authored design is updated. In-progress authority SHALL be limited to current task attempts. Supporting effects SHALL be necessary to the designed behavior. BPMN pools SHALL group functions or flows within a service and SHALL NOT alone mandate separate services.

#### Scenario: Pool selected
- **WHEN** a pool contains multiple open nodes and references shared context
- **THEN** eligible nodes are evaluated once without opening closed neighbors or generating duplicate services

#### Scenario: Closed design updated
- **WHEN** the design skill saves a closed node’s implementation description
- **THEN** it automatically becomes open and is evaluated without requiring another status approval or Play action

#### Scenario: Supporting code needed
- **WHEN** a designed function needs routing changes
- **THEN** the task includes only necessary bounded wiring without speculative persistence or adjacent product features

### Requirement: Truthful live task presentation
The task UI SHALL show the single current queue, node links, actual worker identity/provider, execution phase, latest activity, dependencies, and concise blockers. Multiple executing tasks SHALL be visible simultaneously. Historical plans SHALL be read-only and SHALL NOT be execution selectors.

#### Scenario: Concurrent workers displayed
- **WHEN** multiple providers acknowledge active coding attempts
- **THEN** each task displays its actual worker and current phase rather than a generic running animation

#### Scenario: Dispatch not acknowledged
- **WHEN** a provider has not acknowledged execution
- **THEN** the task is shown as dispatched or waiting rather than executing

### Requirement: Three-state node evaluation lifecycle
The only node lifecycle statuses SHALL be open (green, evaluate), in-progress (orange, current tasks actually executing), and closed (white, do not evaluate). Evaluation SHALL automatically close a node when its current documented behavior is already running as expected, without inventing a code task. A node SHALL close after implementation only when all associated task scopes have been evaluated against its current design and all required work is satisfied. Waiting, queued, blocked, and disconnected work SHALL NOT alone produce in-progress. Lifecycle updates SHALL be generation-checked and aggregated across current attempts so stale results cannot close newer design.

#### Scenario: Already implemented
- **WHEN** an open node is evaluated and focused evidence shows its documented behavior runs as expected
- **THEN** the node automatically becomes closed/white with a brief no-work result

#### Scenario: Worker starts
- **WHEN** a provider acknowledges actual execution of a node-linked task
- **THEN** the node becomes in-progress/orange

#### Scenario: Question blocks remaining work
- **WHEN** a worker yields a task to await an answer and no other task on that node executes
- **THEN** the node becomes open/green with a question indicator

#### Scenario: All current work satisfied
- **WHEN** the last required current-generation task is integrated and its behavior is confirmed
- **THEN** the node becomes closed/white

#### Scenario: Old result arrives
- **WHEN** a newer design edit has reopened a node while an older attempt completes
- **THEN** that old result cannot close the node or satisfy the newer work

#### Scenario: Manual close during execution
- **WHEN** a user closes a node with an active remote attempt
- **THEN** the runtime cancels outstanding authority and requests remote cancellation while exposing any pending process acknowledgement

### Requirement: Controller questions without idle workers
A worker encountering a required unanswered design question SHALL persist a question linked to the node, task, and design generation, yield the affected work, and take another ready task. The controller SHALL ask the user in the active chat. Remote Codex users SHALL be able to answer through the app; Codex and Dot adapters SHALL carry question/answer correlation. An answer SHALL reconcile only applicable current work without pausing independent development or creating another session.

#### Scenario: Question during remote implementation
- **WHEN** a remote worker cannot implement a required detail without a user decision
- **THEN** the controller asks in chat and that worker starts another ready task while other workers continue

#### Scenario: Answer through Codex app
- **WHEN** the user answers the controller question through the remote Codex app
- **THEN** the answer reaches the correlated durable question and affected work becomes eligible without a new build request

#### Scenario: Answer to superseded design
- **WHEN** an answer arrives for a question whose node design changed
- **THEN** the controller reconciles or clarifies that answer against current design and does not apply stale authority

### Requirement: BPMN image updates in chat
The controller SHALL use the BPMN-to-image capability to show the actual saved flow in chat after large design changes or a batch adding many nodes. The image SHALL identify its saved diagram revision and reflect current lifecycle colors. Image rendering SHALL NOT block code dispatch or create feature tasks. Missing rendering capability SHALL be reported while implementation continues.

#### Scenario: Large saved flow update
- **WHEN** an approved saved change adds many BPMN nodes
- **THEN** the controller renders the resulting BPMN and shows its image in chat with its saved revision

#### Scenario: Renderer unavailable
- **WHEN** a large saved change is ready but image rendering fails or is unsupported
- **THEN** the controller reports the limitation and links the live diagram while ready coding tasks continue


### Requirement: Automatic task management without individual execution switches
The system SHALL NOT expose individual task pause/resume, enable/disable, skip, or cancellation controls. Node updates SHALL automatically reconcile task validity by node and scope of change. Session-level pause SHALL remain available without introducing manual per-task scheduling gates.

#### Scenario: Design update retains valid tasks
- **WHEN** a node update leaves one task scope valid, invalidates another, and adds a third scope
- **THEN** the valid task retains its ID and running/completed work, the invalid task disappears from the active queue and cannot complete, and a distinct node/scope task is created for the new work without manual task controls

#### Scenario: Task list controls
- **WHEN** the developer views tasks through chat or the web app
- **THEN** no per-task pause, on/off, skip, or cancellation control is presented

### Requirement: Goal tasks and configured system pools
The task command SHALL add or update explicit developer goal work in the current controller queue without requiring a design node. Goal tasks SHALL be uniquely identified by session/goal and scope of change, retain their IDs on updates, and survive unrelated design edits. Systems SHALL be represented as named BPMN pools whose attached Markdown can hold configuration details. Referenced system pools and their current attached Markdown SHALL be included in goal-task execution context without creating a copied specification.

#### Scenario: Deploy a system for the goal
- **WHEN** the developer adds Deploy rustFS through task and references the rustFS system pool
- **THEN** the queue gains a goal task without a fabricated design node and its worker receives the pool’s attached configuration Markdown

#### Scenario: Update direct goal work
- **WHEN** the developer changes details of an existing goal/scope task
- **THEN** the task keeps its identity and workers receive the updated details while unrelated work continues

### Requirement: Shared background execution launcher
Build and web Play SHALL invoke the same start-execution operation on the current session and use native background agents for ready tasks. Build SHALL return control after launching agents without a new plan, interview, or whole-design validation. The design/controller SHALL use High thinking and implementation subagents SHALL use Low thinking through supported native settings. Web Play SHALL become Stop while agents execute; Stop SHALL request a session-wide cooperative stop. Unsupported native background/effort capabilities SHALL be reported truthfully.

#### Scenario: Start from chat or diagram
- **WHEN** the developer invokes build or clicks Play
- **THEN** the same current queue starts execution through Low-thinking native background workers and the High-thinking controller remains available for design conversation

#### Scenario: Stop executing agents
- **WHEN** Stop is activated while agents run
- **THEN** new dispatch stops and the controller requests native agent termination, showing outstanding commands truthfully

### Requirement: Named-node approval outline in chat
Design approval SHALL occur in the controller chat and SHALL show an outline grouped by node names with specific behavior and scope changes in design language. Node IDs, paths, revisions, and implementation jargon SHALL NOT be presented as approval content. Approval SHALL apply the typed changes directly to saved BPMN/Markdown without browser interaction.

#### Scenario: Remote approval updates BPMN
- **WHEN** the developer approves the named-node change outline through remote chat
- **THEN** the changes are saved and affected nodes are evaluated without a web-app approval or Play click

### Requirement: Selected-node Build tab
The Build tab SHALL show current tasks belonging to the selected diagram node. An open/green node SHALL show queued or waiting tasks; an in-progress/orange node SHALL show actual executing tasks and activity; a closed/white node SHALL show no current tasks. Completed evidence SHALL remain history rather than appearing as executable work. The full session queue SHALL remain available for goal tasks and overview.

#### Scenario: Select nodes by lifecycle
- **WHEN** the developer selects a green, orange, or white node
- **THEN** the Build tab follows that exact node and respectively shows pending work, executing work, or no current tasks
