## Purpose

Help users understand current AI build activity and direct execution through a simple mobile task list with trustworthy progress and acknowledged controls.

## ADDED Requirements

### Requirement: One active plan per chat session
The runtime SHALL retain saved plan revisions with a stable chat ID and human-readable chat name. Each chat SHALL have at most one active plan per project; separate chats MAY execute independent plans concurrently, including plans for the same root. Activating a different plan SHALL suspend only that chat's previous plan without deleting it. An executing prior worker SHALL receive a cooperative pause request, and the replacement SHALL NOT claim work or finalization until the prior worker has checkpointed safely. Completed, stale, and suspended revisions SHALL remain available for review with their own approvals and evidence. Previously deleted records cannot be recovered by migration. Legacy unowned plans SHALL appear under Unassigned chat.

#### Scenario: Two chats execute
- **WHEN** SDK and memory service chats each claim their own active plan
- **THEN** both claims remain valid and neither changes the other's active plan

#### Scenario: A chat changes plans
- **WHEN** a chat activates a different saved or new plan
- **THEN** its previous plan is suspended with its evidence preserved, and the new worker waits for any prior claim to checkpoint

#### Scenario: A user changes the viewed chat
- **WHEN** the user selects a chat by name in the Build screen
- **THEN** the screen displays that chat's active plan and execution status without mutating plans, claims, or execution in any chat

#### Scenario: Saved plan is reviewed
- **WHEN** the user selects a saved plan belonging to the viewed chat
- **THEN** its revision, approvals, test evidence, and status are shown without activating it; execution changes only through explicit Resume

#### Scenario: Resume detects changed authority
- **WHEN** a suspended plan's selected spec or project source snapshot has changed
- **THEN** resume rejects execution, retains the original revision and evidence as stale, and requires a fresh revision with revalidated approvals and tests

### Requirement: Simple truthful completion checklist
The mobile screen SHALL show one ordered human-readable task list with a completion count and a compact current-activity summary. Completion markers and strikethrough SHALL indicate only verified completed work. Scheduling switches SHALL be separately labeled as enabling or skipping unfinished tasks. Each row SHALL show its task text and concise execution state, with technical details optional. The default view SHALL be a compact upload-style queue with task names, scheduling switches, and per-task verification bars; completed task names SHALL be struck through. Active rows SHALL expose their reported phases, and bars SHALL distinguish verified checks from indeterminate work without inventing a percentage. Navigation SHALL use secondary schematic text links independent of task text and controls. The screen SHALL remain usable with keyboard and assistive technology and at 320 CSS pixels without horizontal scrolling.

#### Scenario: Enabled task is unfinished
- **WHEN** an enabled task is pending or active
- **THEN** its completion indicator is unchecked and its state describes pending or current work

#### Scenario: Schematic link is followed
- **WHEN** the user activates a task's schematic text link
- **THEN** the exact linked element is revealed, selected, and centered, or an unresolved-link message is shown without selecting a similarly named element

#### Scenario: All implementation steps pass but final checks remain
- **WHEN** implementation is verified but integration or required publication is unfinished
- **THEN** finalization remains visible as unfinished work and the screen does not report build completion

### Requirement: Current activity remains observable
The screen SHALL show the current step, elapsed time, latest bounded factual activity, and last worker contact. Activity SHALL be distinguished from verified completion. Outdated contact SHALL show disconnected or unknown status under the declared heartbeat policy. Refreshes SHALL preserve drafts, focus, and disclosure state without repeatedly stealing scroll position.

#### Scenario: Long verification command runs
- **WHEN** the worker has reported starting tests but no result yet
- **THEN** the screen shows that activity and elapsed time without advancing completion or inventing passing checks

#### Scenario: Runtime becomes unreachable
- **WHEN** polling fails or contact expires
- **THEN** the screen labels cached progress and outstanding controls as unconfirmed and retains last contact

### Requirement: Skip and guide controls have visible outcomes
Users SHALL be able to skip or restore unfinished tasks and submit bounded free-text guidance for a task or step. Requests SHALL be durable, revision checked, and show pending, acknowledged, rejected, or replanning-required outcomes. Active skips SHALL take effect at safe checkpoints with partial evidence retained. Skipped required work SHALL remain incomplete and block dependent work. Guidance SHALL never grant new scope or modification permission. Pause/resume, questions, and verified MVP handoff SHALL remain available through simple contextual controls.

#### Scenario: User skips current work
- **WHEN** Skip task is saved during an active command
- **THEN** the UI shows skip requested until a safe worker checkpoint acknowledges it, then shows skipped incomplete and any dependency blockage

#### Scenario: User guides the current task
- **WHEN** guidance is saved for a task
- **THEN** its exact text survives refresh and restart, and the UI shows awaiting worker until the adapter acknowledges reading that revision

#### Scenario: Concurrent guidance conflicts
- **WHEN** a client saves guidance using an obsolete progress revision
- **THEN** the runtime rejects the stale update and returns current state without overwriting accepted guidance

#### Scenario: Guidance requests extra scope
- **WHEN** guidance asks for behavior beyond the captured plan or protected modification authority
- **THEN** the worker reports replanning or permission required and leaves the affected work incomplete

### Requirement: Screen and worker share chat-scoped activity records
The screen and build adapter SHALL use the workflow graph's persisted plan, claim, and step identifiers for the owning chat. The screen SHALL preserve the user's viewed chat across polling and display its active plan unless explicitly reviewing a saved revision. Viewing another chat SHALL NOT send a selection control or change execution. The adapter SHALL report a bounded factual activity and explicit phase before each bounded action and before/after long calls. Authoring and testing SHALL require an already-published active step. Activity and phase timestamps SHALL be distinct from heartbeats. Missing or expired reports SHALL be displayed honestly.

#### Scenario: Another chat claims work
- **WHEN** a worker claims work while the browser is viewing a different chat
- **THEN** polling preserves the viewed chat and updates its own exact plan and activity

#### Scenario: Worker starts testing
- **WHEN** the adapter reports testing for its started visible step
- **THEN** the screen displays that step's readable name and Testing phase using the same persisted revision exposed through MCP

#### Scenario: Unnamed diagram transition
- **WHEN** a task refers to an unnamed transition such as Sui_P2
- **THEN** the primary display uses its named endpoints or requests clarification, and the technical identifier appears only in details and schematic links

### Requirement: Visible concurrent steps within one root
The current plan SHALL support up to four independent, dependency-ready steps under its single focused work-item claim when each explicitly declares parallel execution and either read-only work or bounded non-overlapping write paths. The runtime SHALL reject overlapping paths, unbounded parallel writes, unmet dependencies, and overlap with exclusive steps. Each active step SHALL retain its own phase, activity timestamp, verification bar, and result. Global skip/pause checkpoints SHALL require the coordinator to quiesce its children before releasing the shared authority. Restart SHALL retain completed results and return interrupted steps to pending.

#### Scenario: Two independent steps are executing
- **WHEN** one declared read-only check and one step with disjoint declared source writes are started under the current claim
- **THEN** both appear active with independent bars and phases, and completion of one leaves the other active

#### Scenario: Source writes overlap
- **WHEN** another step attempts to start with overlapping declared paths or while an exclusive step is active
- **THEN** the runtime refuses that concurrent start and the step remains queued

### Requirement: Task names retain schematic language
Every implementation row SHALL retain its authored schematic work-item name even when a worker supplies a narrower execution title. Worker detail SHALL remain secondary. New adapter task labels SHALL use exact authorized node names with an action, and derive narrower or grouped summaries from their descriptions without inventing domain concepts or expanding claim authority.

#### Scenario: Worker title obscures its source
- **WHEN** a worker publishes an abstract verification title for Get Gas Object
- **THEN** the primary row names Get Gas Object, with the worker title secondary and the exact schematic link retained

### Requirement: Verified node completion advances diagram status
Successful whole-node completion SHALL persist one server-owned transition from new to modify or modify to locked. Failed, partial, skipped, open, locked, and synthetic integration work SHALL NOT advance a node. Retries and finalization SHALL NOT advance a node twice in one build. Persisted receipts SHALL recover interrupted publication; dirty browser documents SHALL defer publication. The current plan SHALL remain valid across exactly its own recorded completion transitions while other model changes retain stale-authority checks. Open diagram tabs SHALL refresh completed statuses while preserving view and selection and protecting local edits.

#### Scenario: New node completes
- **WHEN** all required node evidence is accepted
- **THEN** that node becomes modify and remains modify through the rest of this build

#### Scenario: Modified node completes
- **WHEN** all required node evidence is accepted for a modify node
- **THEN** it becomes locked without invalidating remaining claimed scope
