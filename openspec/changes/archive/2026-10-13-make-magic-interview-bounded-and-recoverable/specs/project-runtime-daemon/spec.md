## MODIFIED Requirements

### Requirement: Current workflow persistence
The runtime SHALL retain the current bounded interview summary, current proposal, latest publication receipt, and a bounded history of versioned build plans with separate progress and evidence records needed to resume work. Build plans SHALL be stored beneath `.ss/workflows`, validated against the current project and protocol on load, and excluded from the authoritative schematic source manifest. The runtime SHALL NOT retain credentials, unrestricted transcripts, copied requirement corpora, or executable orchestration scripts. It SHALL retain bounded user-authored magic answers, design decisions, documentation drafts, proposal outcomes, and safe recovery checkpoints beneath `.ss/workflows`, excluded from the authoritative source manifest. Closing or failure SHALL NOT delete these records. Records SHALL validate project, protocol, scope, and revisions on load, survive runtime restart, and remain available for Markdown export and explicit deletion. Capacity exhaustion SHALL be reported before accepting unsaved work; the runtime SHALL NOT silently evict unfinished sessions. Writes SHALL preserve the last valid checkpoint when interrupted.

#### Scenario: UI is opened after an AI proposal
- **WHEN** a current proposal is waiting and the developer opens `./ssw`
- **THEN** the UI resumes that proposal on its affected diagram

#### Scenario: Build host starts after Play
- **WHEN** one or more open plans were created before Codex or Claude starts
- **THEN** the runtime restores their scope labels, semantic versions, lifecycle states, work progress, and bounded evidence

#### Scenario: Persisted plan belongs to another project
- **WHEN** a plan's project identity does not match the initialized project
- **THEN** the runtime rejects that plan without exposing it as executable work

#### Scenario: Legacy Play request exists
- **WHEN** an initialized project contains a compatible legacy `.ss/workflows/play.json`
- **THEN** the runtime migrates or presents it through a bounded compatibility path without modifying authored diagrams or Markdown

## ADDED Requirements

### Requirement: Magic checkpoint recovery
The runtime SHALL acknowledge each magic answer and documentation checkpoint only after durable local persistence. Replayed requests SHALL NOT duplicate answers, consume extra question budget, or apply a proposal twice. Stale saved proposals SHALL require regeneration against current revisions before approval.

#### Scenario: Runtime restarts
- **WHEN** the runtime restarts after a saved answer or failed proposal
- **THEN** the same answers, question count, documentation, and recovery status can be resumed

#### Scenario: Interrupted write
- **WHEN** a checkpoint write is interrupted
- **THEN** the previous valid checkpoint remains loadable and the incomplete write is reported safely

#### Scenario: Source changes while closed
- **WHEN** the diagram changes after a session was saved
- **THEN** recovery retains its design notes but refreshes context and invalidates stale application authority

