## MODIFIED Requirements

### Requirement: Implementation Status
The editor SHALL persist exactly open, in-progress, or closed for eligible BPMN/CMMN nodes and edges. Open SHALL mean evaluate current implementation details in node Markdown and linked context for tasks; closed SHALL exclude evaluation until reopened or its authored design is updated. Runtime-owned in-progress SHALL mean current linked tasks are actually executing. Users SHALL be able to open or close nodes through the editor; saved design-skill updates SHALL automatically open affected nodes. Manual changes SHALL use undo/redo, dirty tracking, and automatic save; restoring a historical in-progress value SHALL NOT manufacture execution authority. Missing/unrecognized status SHALL normalize to closed. Status SHALL NOT prevent manual design editing.

#### Scenario: Open a closed node
- **WHEN** the user changes a node from closed to open
- **THEN** the saved node becomes evaluation-eligible and the session evaluates it without another Play or permission prompt

#### Scenario: Update design
- **WHEN** the design skill saves a node’s design or implementation Markdown
- **THEN** the affected node is opened and evaluated automatically

#### Scenario: Reload diagram
- **WHEN** a diagram with saved lifecycle statuses is rendered or reimported
- **THEN** all nodes show their current reconciled lifecycle immediately without requiring selection

#### Scenario: Runtime owns execution status
- **WHEN** no current attempt is actually executing a node’s tasks
- **THEN** the editor cannot assert in-progress merely from a manual status assignment

#### Scenario: No eligible selection
- **WHEN** no eligible BPMN/CMMN node or edge is selected
- **THEN** the manual status control is unavailable and no status changes

#### Scenario: User selects an eligible element
- **WHEN** an eligible element is selected
- **THEN** metadata shows its open, in-progress, or closed status and precise meaning

#### Scenario: User marks development scope
- **WHEN** a user opens a node
- **THEN** it becomes green, is saved through the command stack, and enters evaluation

#### Scenario: Persisted status is reopened
- **WHEN** a saved diagram is opened
- **THEN** all nodes restore reconciled lifecycle presentation before selection

#### Scenario: Diagram is rerendered from XML
- **WHEN** current saved XML is reimported
- **THEN** lifecycle presentation is rebuilt before interaction

#### Scenario: User clears development scope
- **WHEN** a user closes a node
- **THEN** it becomes white and is excluded from evaluation until opened or its design is updated

#### Scenario: Unsupported element is selected
- **WHEN** an unsupported element is selected
- **THEN** the status control is unavailable

### Requirement: Status color and non-color presentation
The editor SHALL render open nodes green, in-progress nodes orange, and closed nodes white from first visible rendering, preserving model outlines, icons, labels, selection cues, and type semantics. It SHALL expose the status and meaning as text and accessible labels. Queued or question-blocked nodes SHALL be open/green unless another task for that node actually executes. BPMN image snapshots SHALL use the same lifecycle colors.

#### Scenario: Visible execution
- **WHEN** two independent node tasks are actually executing
- **THEN** both nodes appear orange while waiting nodes remain green and satisfied nodes appear white

#### Scenario: Status accessible
- **WHEN** a user reads selected metadata or an accessible node description
- **THEN** the exact status and its evaluation/execution meaning are available without relying on color

#### Scenario: Selection cue
- **WHEN** a status-colored node is selected or hovered
- **THEN** its lifecycle fill and interaction outline remain distinguishable

#### Scenario: Diagram opens with persisted status colors
- **WHEN** a diagram becomes visible
- **THEN** all nodes show green/open, orange/in-progress, or white/closed without selection

#### Scenario: Node status changes color
- **WHEN** a node transitions between the three lifecycle states
- **THEN** its fill immediately changes to the corresponding lifecycle color

#### Scenario: Status is interpreted without color
- **WHEN** a user reads metadata or accessible labeling
- **THEN** the lifecycle status and meaning are explicit text

#### Scenario: Node retains interaction cues
- **WHEN** a node is selected or focused
- **THEN** its status fill and interaction cues remain legible

