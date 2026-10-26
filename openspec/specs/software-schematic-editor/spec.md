# Software Schematic Editor

## Purpose

Provide a polished, self-contained browser workspace for editing, documenting, and automatically saving CMMN business anchors and BPMN compositions.
## Requirements
### Requirement: Two-column schematic workspace
The web application SHALL present a polished, responsive diagram column on the left and a metadata/documentation column on the right, with the diagram column occupying the larger share of the available workspace.

#### Scenario: Application opens
- **WHEN** the initialized application loads successfully
- **THEN** it displays the project's sole root anchor in the left editor and the current diagram documentation in the right column

#### Scenario: Workspace is resized
- **WHEN** the browser viewport changes within the supported desktop range
- **THEN** both columns remain usable without overlapping controls, clipped primary actions, or unreadable documentation

### Requirement: Organization-grade visual system
The web application SHALL use a cohesive visual system for typography, color, spacing, icons, controls, elevation, focus, and interaction states, and SHALL present a production-quality interface appropriate for daily use across a development organization.

#### Scenario: User navigates the primary workspace
- **WHEN** the user views tabs, canvas controls, metadata fields, documentation actions, and save status
- **THEN** the elements use consistent hierarchy, alignment, density, and interaction treatment

#### Scenario: Interactive control changes state
- **WHEN** a control is hovered, focused, selected, disabled, pending, or failed
- **THEN** its state is visually distinct and does not rely on color alone where that would obscure meaning

### Requirement: Self-contained web assets
The initialized application SHALL load all browser code, styles, fonts, icons, and third-party libraries from packaged files beneath `.ss/` and SHALL make no runtime dependency request to a CDN or package registry.

#### Scenario: Project is opened without internet access
- **WHEN** the wrapper launches in an offline environment
- **THEN** the complete styled interface and all editing and rendering libraries load from the initialized project

### Requirement: Tabbed diagram editing
The diagram column SHALL provide one retained, selectable editor tab per complete canonical `.cmmn` or `.bpmn` path and SHALL use the corresponding bundled modeler to render and edit each diagram. The project's normalized sole root anchor tab SHALL remain open as the navigation entry point and SHALL NOT expose an actionable close control or be removable through the tab-close operation. Every other diagram tab SHALL display a keyboard-accessible `x` close control. Closing a permitted tab SHALL remove that retained editor session and release its UI/modeler resources without changing other open sessions; when an active auxiliary tab closes, the application SHALL select the nearest remaining tab, preferring the next tab and otherwise the previous tab. The application SHALL safely flush queued automatic persistence for the closing tab before releasing it, but SHALL NOT wait for queued or processing graph-refresh work to finish.

#### Scenario: Multiple diagrams are opened
- **WHEN** the user opens supported diagram files with different canonical paths
- **THEN** each file has one retained tab, switching tabs preserves each editor session, and every tab except the sole root anchor has a visible `x` close control

#### Scenario: An open diagram is requested again
- **WHEN** the application requests a BPMN path that already has a tab
- **THEN** it focuses the existing tab without creating a duplicate

#### Scenario: Inactive tab is closed
- **WHEN** the user activates the `x` on an inactive tab
- **THEN** the application closes and releases that tab without activating it or changing the current tab

#### Scenario: Active tab is closed
- **WHEN** the user activates the `x` on the active tab while other tabs remain
- **THEN** the application flushes durable persistence, releases its editor without waiting for graph processing, and activates the next tab or the previous tab when no next tab exists

#### Scenario: Root main diagram is displayed
- **WHEN** the project root anchor tab is open
- **THEN** it has no actionable `x` control and the tab-close operation refuses to remove its editor session

#### Scenario: Last auxiliary tab is closed
- **WHEN** the user closes the only auxiliary tab
- **THEN** the application releases that editor session and returns to the retained root anchor tab

#### Scenario: Nested main diagram is displayed
- **WHEN** a composition opens a nested path such as `schematics/orders/main.bpmn`
- **THEN** that tab has an actionable `x` control because protection is based on the normalized root path rather than the filename

### Requirement: Compact selected-item metadata
The inspector SHALL expose exactly ID, Type, Label, Name, Implementation Status, and Documentation for a selected diagram element. ID, Label, Name, Implementation Status, and Documentation SHALL be editable when applicable; Type SHALL be read-only. Documentation SHALL be the Markdown editing surface, not a path field. The editor SHALL NOT expose Qualified Name, Documentation path, or External process fields.

#### Scenario: User selects a BPMN node or edge
- **WHEN** a BPMN node or edge is selected in the active editor
- **THEN** the inspector shows ID, Type, Label, Name, Implementation Status, and its Documentation editor

#### Scenario: User edits Name
- **WHEN** the user enters a valid short parent-scoped Name or fully qualified override
- **THEN** the authored Name is stored and its resolved identity determines the associated composition while Documentation remains ID-bound

#### Scenario: User updates an element label
- **WHEN** the user changes the selected element's label in the metadata header
- **THEN** the active BPMN model updates its name and schedules the diagram for automatic save

#### Scenario: User updates an element ID
- **WHEN** the user submits a valid unused BPMN ID
- **THEN** the model adopts the ID and any existing documentation file is renamed from the old ID to the new ID without overwriting another file

### Requirement: Name required before subprocess navigation
When a user opens a call activity, subprocess, or CMMN Process Task by double-clicking it or selecting its composition link and the element has no Name, the editor SHALL show a modal dialog that collects a valid short process Name or fully qualified `package.Process` override. A short Name SHALL inherit the parent diagram package. The editor SHALL NOT generate a fallback Name or create a composition until the user submits a valid Name.

#### Scenario: Unnamed subprocess is opened
- **WHEN** the user double-clicks an unnamed subprocess or selects its subprocess link icon
- **THEN** a Name dialog opens and the composition remains unopened

#### Scenario: Valid Name is submitted
- **WHEN** the user submits `sales.checkout.PlaceOrder`
- **THEN** the exact Name is stored on the element and the shared subprocess composition opens

#### Scenario: Name dialog is cancelled
- **WHEN** the user cancels the Name dialog
- **THEN** the subprocess remains unnamed and no composition is created

### Requirement: Markdown display and source editing
The remainder of the right column SHALL render the selected item's Markdown by default and SHALL provide an edit icon that switches between rendered content and Markdown source.

#### Scenario: Documentation is viewed
- **WHEN** a diagram or supported BPMN or CMMN element becomes the current documentation target
- **THEN** its Markdown is rendered, including Mermaid fenced blocks rendered as diagrams

#### Scenario: User enters documentation edit mode
- **WHEN** the user activates the edit icon
- **THEN** the rendered view is replaced by an editable Markdown source control containing the same content

#### Scenario: User leaves documentation edit mode
- **WHEN** the user activates the edit icon while source is visible
- **THEN** the current source is saved and the column returns to rendered Markdown

### Requirement: Project-aware browser title
The local server SHALL expose the initialized project's directory basename as read-only project metadata without exposing its absolute filesystem path. After loading that metadata, the web application SHALL set the browser document title to `Software Schematic - <project name>`. If a non-empty project name cannot be resolved or loaded, the title SHALL remain `Software Schematic` without a trailing separator.

#### Scenario: Named project opens
- **WHEN** SSW is served for a project rooted at `/work/order-service`
- **THEN** the browser title becomes `Software Schematic - order-service`

#### Scenario: Project name contains spaces or Unicode
- **WHEN** the initialized project directory is named `Café Platform`
- **THEN** the browser title displays `Software Schematic - Café Platform` as plain text

#### Scenario: Project metadata is unavailable
- **WHEN** project metadata cannot provide a non-empty directory basename
- **THEN** the browser title remains `Software Schematic`

### Requirement: Fullscreen workspace control
The SSW top bar SHALL provide a fullscreen control that uses the browser Fullscreen API to enter fullscreen for the application shell and exit the document's fullscreen state. The control SHALL derive its state from the document's actual fullscreen element, SHALL show a maximize icon labeled `Enter full screen` when windowed, and SHALL show a minimize icon labeled `Exit full screen` while fullscreen. Following each fullscreen transition, the application SHALL resize and fit the active diagram canvas to its changed viewport. Unsupported or rejected fullscreen operations SHALL leave the current state intact and report an actionable failure.

#### Scenario: User enters fullscreen
- **WHEN** the application is windowed and the user activates `Enter full screen`
- **THEN** the application shell requests browser fullscreen and, after success, the control shows `Exit full screen` and the active diagram is resized and fitted

#### Scenario: User exits fullscreen with the control
- **WHEN** the application is fullscreen and the user activates `Exit full screen`
- **THEN** the document exits fullscreen, the control restores `Enter full screen`, and the active diagram is resized and fitted

#### Scenario: User exits fullscreen externally
- **WHEN** fullscreen ends through Escape or browser chrome
- **THEN** the fullscreen-change event restores the maximize icon, `Enter full screen` label, and unpressed state

#### Scenario: Fullscreen request fails
- **WHEN** the browser does not support or rejects the requested fullscreen operation
- **THEN** the application remains in its actual current state and displays an actionable error without disrupting the active diagram

### Requirement: Markdown read and edit mode control
The Markdown panel SHALL show rendered Markdown in read mode and editable Markdown source in edit mode. Its mode button SHALL represent the action it will perform: a pencil icon with an accessible `Edit Markdown` label in read mode and a book icon with an accessible `Read Markdown` label in edit mode. Activating the pencil SHALL enter edit mode; activating the book SHALL save the current source, render it, return to read mode, and restore the pencil icon.

#### Scenario: User enters Markdown edit mode
- **WHEN** the Markdown panel is in rendered read mode and the user activates the pencil button
- **THEN** the panel displays editable Markdown source and changes the button to a book labeled `Read Markdown`

#### Scenario: User returns to Markdown read mode
- **WHEN** the Markdown panel is in source edit mode and the user activates the book button
- **THEN** the application saves the current source, displays its rendered Markdown, and changes the button to a pencil labeled `Edit Markdown`

#### Scenario: Mode control is interpreted without its icon
- **WHEN** a user navigates the Markdown mode control with assistive technology or cannot identify the icon
- **THEN** the control announces `Edit Markdown` in read mode or `Read Markdown` in edit mode

### Requirement: Implementation Status
The SSW editor SHALL let a user assign exactly one Implementation Status of `new`, `locked`, `modify`, or `open` to each eligible BPMN or CMMN node or edge. The statuses SHALL mean, respectively, that development must create the represented work/content, must not change the element, is allowed and expected to change the element, or is context-only and outside implementation scope. An element with no assigned or recognized status SHALL be treated as `open`. Status SHALL guide agents and SHALL NOT prevent manual editing. The editor SHALL persist recognized non-default status as SSW diagram XML metadata, restore every eligible element's status presentation when the diagram is rendered or rerendered without requiring selection, and include status changes in undo/redo, dirty state, and automatic save. Green `new` and orange `modify` elements SHALL be the only eligible development targets; gray `locked` and white `open` elements SHALL remain readable context.

#### Scenario: User selects an eligible element
- **WHEN** the user selects a BPMN or CMMN node or edge in the active editor
- **THEN** the selected-item metadata displays its current status and a textual explanation of its development-scope meaning

#### Scenario: User marks development scope
- **WHEN** the user changes an eligible element from `open` to `new` or `modify`
- **THEN** the model records the status through its command stack, renders it green or orange, marks the diagram dirty, and automatically persists it in diagram XML

#### Scenario: Persisted status is reopened
- **WHEN** a saved BPMN or CMMN diagram containing `new`, `modify`, or `locked` metadata is opened
- **THEN** every eligible element restores the same status, color, and accessible meaning as part of initial canvas rendering before the user selects or otherwise interacts with an element

#### Scenario: Diagram is rerendered from XML
- **WHEN** an open tab reimports its BPMN or CMMN XML after a supported reload, rename, conflict-resolution, or revert workflow
- **THEN** every eligible element's status presentation is rebuilt from the reimported model before further user interaction

#### Scenario: User clears development scope
- **WHEN** the user changes an element from `new` or `modify` to `open`
- **THEN** the saved model removes or normalizes the default status metadata and the element is no longer eligible for development scope

#### Scenario: Unsupported element is selected
- **WHEN** the current selection is a label, unsupported diagram root, or no element
- **THEN** the status control is unavailable and no element status changes

### Requirement: Status color and non-color presentation
The editor SHALL render the primary fill of an eligible node green for `new`, grey for `locked`, orange for `modify`, and white for `open` from the first visible rendering of the diagram, while preserving BPMN and CMMN outlines, icons, labels, selection cues, and type semantics. The editor SHALL also expose the status name and LLM meaning in text and accessible labeling so status is not communicated by color alone, including before a node has been selected.

#### Scenario: Diagram opens with persisted status colors
- **WHEN** a BPMN or CMMN diagram containing eligible nodes with persisted statuses becomes visible
- **THEN** every node displays the color for its normalized status without requiring a click, selection, focus, or hover

#### Scenario: Node status changes color
- **WHEN** a user assigns `new`, `locked`, `modify`, or `open` to a node
- **THEN** its primary fill changes immediately to green, grey, orange, or white respectively while its diagram type remains recognizable

#### Scenario: Status is interpreted without color
- **WHEN** a user cannot distinguish the node fill colors or navigates with assistive technology
- **THEN** the selected-item metadata and accessible node description identify the exact status and its LLM meaning

#### Scenario: Node retains interaction cues
- **WHEN** a status-colored node is selected, focused, or hovered
- **THEN** its status fill remains understandable and its existing interaction outline or marker remains visible

### Requirement: Automatic persistence
The application SHALL automatically save changed CMMN or BPMN XML and Markdown after a short debounce, SHALL serialize writes to each path, and SHALL show whether the current content is pending, saved, or failed.

#### Scenario: Diagram model changes
- **WHEN** the user completes one or more supported CMMN or BPMN mutations
- **THEN** the latest model is serialized to its diagram XML format and saved to its original path without a manual save action

#### Scenario: Markdown source changes
- **WHEN** the user pauses after editing Markdown source
- **THEN** the latest source is saved to the selected target's derived Markdown path

#### Scenario: Save fails
- **WHEN** the local server rejects or cannot complete an automatic save
- **THEN** the application shows a failed state and does not report the affected revision as saved

### Requirement: Typed local file operations
The Rust server SHALL expose only the project-metadata read, diagram listing, confined CMMN and BPMN read/write, Markdown read/write, metadata rename, and composition-resolution operations required by the web application; SHALL return only the project directory basename from project metadata rather than its absolute path; and SHALL replace a saved file only after receiving complete content.

#### Scenario: Project metadata is read
- **WHEN** the browser requests project metadata
- **THEN** the server returns the basename of its canonical initialized project root without returning the absolute project or schematics path

#### Scenario: Complete content is saved
- **WHEN** the server receives a valid typed write request for a confined path
- **THEN** it writes a temporary sibling and replaces the target with the complete content

### Requirement: Chat-style assistant interaction
The SSW editor SHALL present each magic-button invocation as a chat-style dialog with a scrollable transcript and a message composer anchored to the bottom of the available dialog viewport. The composer SHALL place a compact send control in its lower corner, keep that control keyboard accessible, and provide an accessible name and tooltip. Activating send or pressing Enter on non-empty input SHALL append the user message, clear the composer immediately, preserve a blank input for the next turn, and display the generated assistant response in the transcript. Shift+Enter SHALL insert a newline, Enter during IME composition SHALL NOT submit, and empty or whitespace-only input SHALL NOT submit. While a conversational response is being generated, the send control SHALL become an accessible stop-generation control.

Completed assistant responses that are eligible to produce changes SHALL expose a labeled `Suggest changes` action beneath the response. A valid structured result SHALL appear inline in the transcript as an outlined `Suggested updates` section containing its grouped changes, assumptions, warnings, a secondary `Continue interview` action, and a prominent `Approve changes` action. The dialog close control SHALL remain available in the header. Icon-only presentation SHALL be limited to conventional send, stop, and close actions and SHALL preserve accessible names, tooltips, focus indication, and sufficient target size.

#### Scenario: User sends from the composer
- **WHEN** the user activates the send control with a non-empty message
- **THEN** the message is appended to the transcript, the composer becomes blank and remains available at the bottom, and the assistant response is displayed as the next transcript entry

#### Scenario: User sends with the keyboard
- **WHEN** the composer contains a non-empty message and the user presses Enter outside an active IME composition
- **THEN** the editor performs the same submission as the send control

#### Scenario: User enters multiline text
- **WHEN** the user presses Shift+Enter in the composer
- **THEN** the editor inserts a newline without submitting the message

#### Scenario: User is composing text with an IME
- **WHEN** an Enter key event occurs before the active composition is complete
- **THEN** the editor does not submit the message

#### Scenario: User stops response generation
- **WHEN** a conversational response is in flight and the user activates the stop-generation control
- **THEN** the editor cancels the active request, retains the already submitted user message, and returns the composer to a send-ready state without creating a proposal

#### Scenario: Assistant response offers structured generation
- **WHEN** an eligible conversational response finishes
- **THEN** a labeled `Suggest changes` action appears beneath that assistant response while the bottom composer remains available

#### Scenario: Structured suggestions are generated
- **WHEN** the user activates `Suggest changes` and the returned plan passes validation
- **THEN** an outlined `Suggested updates` section is appended inline with the complete grouped update list and visible `Continue interview` and `Approve changes` actions

#### Scenario: Dialog viewport is constrained
- **WHEN** the transcript exceeds the available dialog height
- **THEN** the transcript scrolls independently while the composer remains available at the bottom without obscuring the latest content

For magic-button sessions, these behaviors SHALL follow the bounded interview contract: automatic suggestion transition or Draw now replaces the explicit-only transition; closing preserves recovery state. Domain clarification questions count toward the same four-question maximum. Remaining gaps SHALL be recorded as assumptions/unresolved items without declaring the affected contract build-ready. Starting fresh clears only the selected object; reopening its magic action automatically resumes its saved context.



### Requirement: AI assistant palette entry points
The SSW editor SHALL display a magic assistant action in the context palette of every eligible supported diagram shape node and a magic assistant action in the persistent diagram palette. The node action SHALL open a new assistant invocation identified as scoped to that node; the diagram action SHALL open a new assistant invocation identified as scoped to the complete active diagram. Every activation SHALL flush relevant edits, initialize the dialog from current persisted scoped values, and clear any transcript, draft proposal, error, request, or phase state left by an earlier invocation. Both actions SHALL provide accessible names, tooltips, keyboard operation, focus management, and visible hover/focus states consistent with existing palette controls.

#### Scenario: User invokes node assistance
- **WHEN** the user activates the magic action in an eligible node's context palette
- **THEN** the assistant dialog opens in interview mode, identifies the node and active composition as its primary scope, shows an empty invocation transcript, and focuses the prompt input

#### Scenario: User invokes diagram assistance
- **WHEN** the user activates the magic action in the persistent diagram palette
- **THEN** the assistant dialog opens in interview mode, identifies the complete active diagram as its scope, shows an empty invocation transcript, and focuses the prompt input

#### Scenario: Magic action is invoked after another session
- **WHEN** the user activates a magic action after closing or completing an earlier assistant invocation
- **THEN** the dialog starts over from the newly persisted target and diagram values automatically resuming only the newly selected target’s project-local saved context

#### Scenario: Unsupported element palette is viewed
- **WHEN** the current context palette belongs to a connection, label, diagram root, or other unsupported element
- **THEN** it does not expose a node-scoped magic action

#### Scenario: Assistant dialog is dismissed
- **WHEN** the user cancels or closes the assistant dialog before approving a proposal
- **THEN** focus returns to the invoking palette control, the invocation state is saved for automatic same-object resume, and no diagram or documentation content changes


Compatible durable recovery records SHALL be offered for automatic same-object resume; all fresh-invocation and empty-transcript behavior in this requirement applies when starting a new session. Explicit resume SHALL use the bounded interview and fresh-revision contract.



### Requirement: CMMN-rooted tabbed editing
The diagram column SHALL open `main.cmmn` as the retained project-root tab and SHALL open linked BPMN designs as auxiliary tabs. Shared tab controls, breadcrumbs, inspector, Markdown panel, automatic persistence, and save status SHALL operate according to the active diagram type.

#### Scenario: BPMN design opens beside CMMN root
- **WHEN** a user opens `cybling.sdk.Birth` from the root CMMN anchor
- **THEN** the BPMN file receives one selectable auxiliary tab and the root CMMN tab remains retained

### Requirement: Diagram-type-aware controls
The editor SHALL obtain supported element creation, connection, composition, metadata, and modeler operations from the active diagram adapter. It SHALL hide or disable an operation that has no supported equivalent for the active CMMN element rather than applying a BPMN-specific command.

#### Scenario: Unsupported CMMN operation is inspected
- **WHEN** the selected CMMN element does not support a BPMN-only action
- **THEN** the editor does not present that action as available and does not mutate the diagram

### Requirement: CMMN magic actions
The editor SHALL display the existing diagram-scoped magic action for an active CMMN diagram and the existing node-scoped magic action for eligible CMMN elements. Each action SHALL use the same fresh invocation, interview, explicit suggestion transition, preview, continue-interview, approval, close, error, and revert experience as BPMN.

#### Scenario: User invokes CMMN node magic action
- **WHEN** a user invokes the magic action on an eligible CMMN Process Task
- **THEN** a new interview identifies that element and its owning CMMN package as the request scope and contains no state from an earlier invocation

#### Scenario: CMMN proposal needs more discussion
- **WHEN** a user continues the interview from a CMMN structured preview
- **THEN** the preview is invalidated and the current invocation resumes conversational mode without applying changes

For magic-button sessions, these behaviors SHALL follow the bounded interview contract: automatic suggestion transition or Draw now replaces the explicit-only transition; closing preserves recovery state. Domain clarification questions count toward the same four-question maximum. Remaining gaps SHALL be recorded as assumptions/unresolved items without declaring the affected contract build-ready. Starting fresh clears only the selected object; reopening its magic action automatically resumes its saved context.



### Requirement: Business context remains navigable
When a BPMN design is opened from a CMMN Process Task, the editor SHALL retain the originating CMMN tab and SHALL present the two documents as a need-to-design navigation relationship without requiring an intermediate CMMN package diagram.

#### Scenario: Linked BPMN tab opens
- **WHEN** a user opens `cybling.sdk.Birth` from a Process Task in `cybling/main.cmmn`
- **THEN** both tabs remain available and the user can return directly to the CMMN business context

### Requirement: Document and graph save status
The web application SHALL distinguish durable document persistence, asynchronous embedding derivation, and derived graph refresh. After a successful diagram or connected Markdown save, it SHALL report whether relevant embeddings are current, queued, processing, stale, or failed and whether graph refresh is queued, processing, published, failed, or unavailable because the MCP is not running. Expected missing or stale embedding metadata while current derivation is queued or processing SHALL be presented as normal background progress and SHALL NOT produce a warning or error toast. Embedding derivation failure or graph failure SHALL remain actionable, SHALL NOT be represented as a document-save failure, and SHALL NOT roll back authored files.

#### Scenario: Markdown save queues derivation
- **WHEN** connected Markdown saves and its content requires a new embedding artifact
- **THEN** the application reports the document as saved and embedding derivation as queued without waiting for vector generation

#### Scenario: Graph is usable while vectors are pending
- **WHEN** the current source revision is published while embedding derivation remains queued or processing
- **THEN** the application reports graph text retrieval as ready and vector retrieval as pending or degraded

#### Scenario: Pending header does not produce a false warning
- **WHEN** the text-ready refresh for newly saved Markdown reports that its current embedding header is not yet available and derivation is queued or processing
- **THEN** the application continues to show background embedding progress without displaying a graph-warning or error toast

#### Scenario: Save and graph refresh succeed
- **WHEN** current embedding artifacts are published and the running MCP imports them
- **THEN** the application reports current vector readiness and the updated graph artifact identity

#### Scenario: Save succeeds without MCP
- **WHEN** the document saves but no matching MCP process is running
- **THEN** the document remains saved, embedding derivation may continue independently, and the application reports that the graph was not refreshed

#### Scenario: Embedding derivation fails
- **WHEN** Markdown saves but asynchronous embedding generation fails
- **THEN** the application reports the document as saved, vector retrieval as degraded, and an actionable derivation diagnostic

#### Scenario: Save succeeds but graph rebuild fails
- **WHEN** the graph retains its prior source revision after a refresh failure
- **THEN** the application reports the document as saved, graph refresh as failed, and an actionable diagnostic



### Requirement: Strong document revisions and conditional writes
Every typed diagram and Markdown read SHALL return a strong content revision derived from the complete durable content. Every write SHALL provide the revision on which the edit was based and SHALL atomically replace the document only when that expected revision still matches, returning the new content revision on success. Revision correctness SHALL NOT depend on filesystem modification-time granularity or client clocks.

#### Scenario: Conditional save succeeds
- **WHEN** the editor saves complete content with the current expected revision
- **THEN** the server atomically persists it and returns a different strong revision for changed content

#### Scenario: Concurrent update wins first
- **WHEN** another editor or skill has already changed the document after the client's read
- **THEN** the server rejects the stale write with the expected and current revisions and preserves the newer durable content

### Requirement: Actionable concurrent-edit reconciliation
When a conditional write conflicts, the editor SHALL preserve the user's unsaved content, load the current durable content, and present semantic choices to compare, retry when non-overlapping, or explicitly choose a version. It SHALL NOT silently use last-writer-wins. Agent-authored coordinated proposals SHALL be regenerated from current revisions unless a deterministic non-overlapping merge of Markdown can be previewed and explicitly approved.

#### Scenario: Diagram XML conflicts
- **WHEN** a stale diagram write conflicts with a newer durable diagram revision
- **THEN** the editor preserves the local model, blocks automatic overwrite, identifies the competing revision, and offers reload or an explicitly previewed reapplication path

#### Scenario: Markdown edits do not overlap
- **WHEN** local and durable Markdown changes can be deterministically merged without overlapping hunks
- **THEN** the editor may preview the merged document and persists it only after user approval against the current revision

#### Scenario: User resolves conflict in the UI
- **WHEN** the user selects a resolution that replaces current durable content
- **THEN** the editor performs a new conditional write against the displayed current revision and records the resolution as a new revision

### Requirement: Bounded magic interview controls
The magic dialog SHALL display progress toward the four-question maximum, provide Draw now after the user supplies an initial design request, and automatically show Suggested updates at the interview boundary. Drawing SHALL mean preparing a validated proposal, with Approve changes required to commit diagram and documentation changes. Saving, saved, and save-failed status SHALL distinguish durable capture from pending work. Recovery controls SHALL offer resume, retry, Markdown export, and explicit deletion of saved sessions.

#### Scenario: Draw early
- **WHEN** the user selects Draw now before four answers
- **THEN** the assistant generates suggestions from available context and lists assumptions

#### Scenario: Saved work is discovered
- **WHEN** a a saved session exists for the exact invoked object when magic opens
- **THEN** the session resumes automatically for that object, with Start fresh available and no other object’s context merged

#### Scenario: Save fails
- **WHEN** a checkpoint cannot be written
- **THEN** the dialog retains the pending work, reports that it is unsaved, offers export and retry, and does not advance dependent provider or apply operations

### Requirement: Reference deletion confirmation
Before user deletion removes a BPMN call activity or externally composed subprocess, a CMMN Process Task, or a CMMN Case Task package reference, the editor SHALL present one accessible confirmation for the complete deletion selection, including references removed through selected containers. Keyboard and context-menu deletion SHALL use the same confirmation. The dialog SHALL identify the occurrences, occurrence-owned documentation, resolved target diagrams and documentation, and remaining callers outside the selection. It SHALL offer Cancel, Remove reference only, and Remove reference and archive unused content, with preservation as the default. Inline subprocesses without an external target SHALL NOT be described as owning an external composition.

#### Scenario: Cancel deletion
- **WHEN** a user deletes a reference and cancels the confirmation
- **THEN** the diagram, documentation, discovery state, and target files remain unchanged

#### Scenario: Delete several references
- **WHEN** a user deletes a selection containing several references to the same target
- **THEN** one dialog groups the shared target, counts remaining callers after the entire selection is removed, and requests one decision

#### Scenario: Retain target content
- **WHEN** the user chooses Remove reference only
- **THEN** selected occurrences are removed durably while their documentation and target content remain, and the dialog explains that retained files do not recreate deleted occurrences

#### Scenario: Shared target is retained
- **WHEN** another occurrence outside the deletion selection still references a selected target
- **THEN** the dialog identifies that caller and prevents archival of the shared target while still allowing removal of the selected occurrences and archival of their unshared local documentation

#### Scenario: Target is missing or unresolved
- **WHEN** a deleted reference has no existing resolved target
- **THEN** the confirmation states that no target content will be archived and permits reference removal without creating a target

### Requirement: Recoverable deletion interaction
The editor SHALL report reference deletion and archival as complete only after durable success. It SHALL preserve or recover the prior state on failure and offer actionable retry or reconciliation. Open editors and pending saves SHALL NOT recreate archived files. Undo and redo of confirmed deletion SHALL coordinate diagram, documentation, archive, and discovery state under current revision checks; conflicting newer content SHALL remain intact. The user SHALL be able to list archives and explicitly restore an archive without overwriting existing content.

#### Scenario: Archive commit fails
- **WHEN** a confirmed deletion cannot durably archive selected content
- **THEN** the previous diagram and content remain available or recoverable and the editor reports failure without claiming deletion succeeded

#### Scenario: Undo archive deletion
- **WHEN** the user undoes a completed archive deletion and affected revisions are unchanged
- **THEN** the removed occurrences, archived content, and prior discovery state are restored together

#### Scenario: Restore conflicts with a newer file
- **WHEN** an undo or archive restore would overwrite newer active content
- **THEN** the operation stops with an explicit conflict and preserves both newer content and archived content
