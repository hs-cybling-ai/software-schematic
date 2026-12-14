//! Current, mutable node-linked work. Historical plans never select this queue.
use crate::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const PROTOCOL: &str = "live-1";
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn identity(parts: &[&str]) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_vec(parts).unwrap()))
}
fn fail(message: &str) -> Error {
    Error::Message(message.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NodeStatus {
    Open,
    InProgress,
    Closed,
}
impl NodeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in-progress",
            Self::Closed => "closed",
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeInput {
    pub id: String,
    pub label: String,
    pub element_type: String,
    pub evaluation_eligible: bool,
    pub diagram: String,
    pub diagram_revision: String,
    pub source_id: String,
    pub markdown: String,
    pub fingerprint: String,
    pub status: NodeStatus,
    pub linked_context: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub input: NodeInput,
    pub generation: u64,
    pub status: NodeStatus,
    pub published_status: Option<NodeStatus>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TaskState {
    Pending,
    Dispatched,
    Running,
    Blocked,
    Complete,
    Cancelled,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: String,
    pub worker_id: String,
    pub provider: String,
    pub generation: u64,
    pub lease_until: u64,
    pub phase: String,
    pub activity: String,
    pub last_event: u64,
    pub revoked: bool,
    pub stop_acknowledged: bool,
    pub acknowledged: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub generation: u64,
    pub summary: String,
    pub checks: Vec<String>,
    pub changed_paths: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub node_ref: Option<String>,
    pub goal_ref: Option<String>,
    pub system_refs: Vec<String>,
    pub label: String,
    pub purpose: String,
    pub scope_of_change: String,
    pub definition: String,
    pub needs_evaluation: bool,
    pub generation: u64,
    pub state: TaskState,
    pub depends_on: Vec<String>,
    pub attempt: Option<Attempt>,
    pub attempts: Vec<Attempt>,
    pub evidence: Vec<Evidence>,
    pub blocker: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub task_id: String,
    pub node_ref: Option<String>,
    pub generation: u64,
    pub text: String,
    pub answer: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerPublication {
    pub documents: Vec<crate::delivery_protocol::DocumentRevision>,
    pub input_fingerprint: String,
    pub error: Option<String>,
}
impl AnswerPublication {
    pub fn verified(&self) -> bool {
        self.error.is_none() && !self.documents.is_empty()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum GoalStatus {
    Active,
    Completed,
    Replaced,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BuildGoal {
    pub id: String,
    pub text: String,
    pub status: GoalStatus,
    pub history: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub native_process_count: usize,
    pub launch_diagnostic: Option<String>,
    pub goal: String,
    #[serde(default)]
    pub goals: Vec<BuildGoal>,
    pub execution_request: u64,
    pub reasoning_effort: String,
    pub id: String,
    pub chat_id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub paused: bool,
    #[serde(default)]
    pub connected_claim_worker: Option<String>,
    #[serde(default)]
    pub execution_task_id: Option<String>,
    #[serde(default)]
    pub execution_scope_ref: Option<String>,
    pub concurrency: usize,
    pub revision: u64,
    pub tasks: BTreeMap<String, Task>,
    pub questions: BTreeMap<String, Question>,
    #[serde(default)]
    pub blocked_inputs: BTreeMap<String, String>,
    #[serde(default)]
    pub answer_publications: BTreeMap<String, AnswerPublication>,
}
impl Session {
    pub fn awaiting_answer_documentation(&self, task: &Task) -> bool {
        self.questions.values().any(|q| {
            q.answer.is_some()
                && (q.task_id == task.id || q.node_ref.is_some() && q.node_ref == task.node_ref)
                && !self
                    .answer_publications
                    .get(&q.id)
                    .is_some_and(|p| p.verified())
        })
    }
    pub fn has_active_goals(&self) -> bool {
        self.goals.iter().any(|g| g.status == GoalStatus::Active)
    }
    fn arm_execution(&mut self) {
        if !self.paused && self.execution_request == 0 && self.has_active_goals() {
            self.execution_request = 1;
        }
    }
    fn migrate_goal(&mut self) {
        if self.goals.is_empty() && !self.goal.trim().is_empty() {
            let text = self.goal.clone();
            self.add_goal(text);
        }
    }
    fn project_goals(&mut self) {
        self.goal = self
            .goals
            .iter()
            .filter(|g| g.status == GoalStatus::Active)
            .map(|g| g.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
    }
    fn add_goal(&mut self, text: String) -> String {
        let text = text.trim().to_string();
        self.arm_execution();
        if let Some(goal) = self
            .goals
            .iter()
            .find(|g| g.status == GoalStatus::Active && g.text == text)
        {
            return goal.id.clone();
        }
        let id = identity(&[&self.id, "build-goal", &self.goals.len().to_string(), &text]);
        self.goals.push(BuildGoal {
            id: id.clone(),
            text,
            status: GoalStatus::Active,
            history: vec![],
        });
        self.project_goals();
        self.arm_execution();
        self.revision += 1;
        id
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Worker {
    pub reasoning_effort: String,
    pub id: String,
    pub provider: String,
    pub capacity: usize,
    pub remote: bool,
    pub last_contact: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiveState {
    pub implementation_worker_instructions: String,
    #[serde(default)]
    pub legacy_imported: bool,
    pub protocol: String,
    pub project_id: String,
    pub sessions: BTreeMap<String, Session>,
    pub nodes: BTreeMap<String, Node>,
    #[serde(default)]
    pub scope_owners: BTreeMap<String, (u64, String)>,
    #[serde(default)]
    pub node_owners: BTreeMap<String, String>,
    #[serde(default)]
    pub scope_members: BTreeMap<String, Vec<String>>,
    pub workers: BTreeMap<String, Worker>,
    pub sequence: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskDecision {
    pub task_id: String,
    pub valid: bool,
    pub description: Option<String>,
    #[serde(default)]
    pub depends_on: Option<Vec<String>>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScopedTask {
    pub scope_of_change: String,
    pub description: String,
    pub depends_on: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Command {
    Open {
        chat_id: String,
        name: String,
        goal: String,
    },
    SetGoal {
        session_id: String,
        goal: String,
    },
    AddGoal {
        session_id: String,
        goal: String,
    },
    ListGoals {
        session_id: String,
    },
    RefocusGoal {
        session_id: String,
        goal_id: String,
        goal: String,
    },
    ReplaceGoals {
        session_id: String,
        goal_ids: Vec<String>,
        goal: String,
    },
    CompleteGoal {
        session_id: String,
        goal_id: String,
    },
    AddGoalTask {
        session_id: String,
        scope_of_change: String,
        description: String,
        system_refs: Vec<String>,
        depends_on: Vec<String>,
    },
    Start {
        chat_id: String,
        name: String,
        scope_ref: String,
    },
    ReconcileTasks {
        session_id: String,
        node_ref: String,
        generation: u64,
        decisions: Vec<TaskDecision>,
        additions: Vec<ScopedTask>,
    },
    ReanalyzeBlocked {
        session_id: String,
    },
    RegisterWorker {
        worker_id: String,
        provider: String,
        capacity: usize,
        remote: bool,
    },
    AllowConnectedClaim {
        session_id: String,
        worker_id: String,
    },
    Claim {
        session_id: String,
        worker_id: String,
        #[serde(default)]
        task_id: Option<String>,
        #[serde(default)]
        scope_ref: Option<String>,
    },
    Activity {
        session_id: String,
        task_id: String,
        attempt_id: String,
        phase: String,
        message: String,
    },
    Result {
        session_id: String,
        task_id: String,
        attempt_id: String,
        outcome: String,
        summary: String,
        checks: Vec<String>,
        changed_paths: Vec<String>,
    },
    Ask {
        session_id: String,
        task_id: String,
        attempt_id: String,
        question: String,
    },
    /// Remove an obsolete question without answering or publishing documentation.
    DeleteQuestion {
        session_id: String,
        question_id: String,
    },
    Answer {
        session_id: String,
        question_id: String,
        answer: String,
    },
    Execute {
        session_id: String,
        running: bool,
        #[serde(default)]
        task_id: Option<String>,
        #[serde(default)]
        scope_ref: Option<String>,
    },
    AcknowledgeStop {
        session_id: String,
        attempt_id: String,
    },
}
#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    pub state: LiveState,
}
impl Store {
    pub fn open(project: &Path, project_id: &str) -> Result<Self> {
        let path = project.join(".ss/workflows/sessions.grafeo");
        let mut state = crate::workflow_graph::load_live(&path)?.unwrap_or(LiveState {
            implementation_worker_instructions:
                crate::delivery_runtime::IMPLEMENTATION_WORKER_INSTRUCTIONS.into(),
            legacy_imported: false,
            protocol: PROTOCOL.into(),
            project_id: project_id.into(),
            sessions: BTreeMap::new(),
            nodes: BTreeMap::new(),
            scope_owners: BTreeMap::new(),
            node_owners: BTreeMap::new(),
            scope_members: BTreeMap::new(),
            workers: BTreeMap::new(),
            sequence: 0,
        });
        if state.project_id != project_id || state.protocol != PROTOCOL {
            return Err(fail("live workflow project/protocol mismatch"));
        }
        for session in state.sessions.values_mut() {
            // One migration analysis for legacy blockers; subsequent restarts use persisted inputs.
            for task in session
                .tasks
                .values()
                .filter(|t| t.state == TaskState::Blocked)
            {
                session.blocked_inputs.entry(task.id.clone()).or_default();
            }
            session.migrate_goal();
            session.arm_execution();
            session.native_process_count = 0;
            for task in session.tasks.values_mut() {
                if let Some(attempt) = task.attempt.as_mut() {
                    if attempt.worker_id.starts_with("ssw-native-") {
                        Self::recover_native(task);
                    } else {
                        attempt.acknowledged = false;
                        attempt.phase = "reconnecting".into();
                        task.state = TaskState::Dispatched;
                    }
                }
            }
        }
        state.implementation_worker_instructions =
            crate::delivery_runtime::IMPLEMENTATION_WORKER_INSTRUCTIONS.into();
        if state.retire_inactive_workers(now()) > 0 {
            crate::workflow_graph::save_live(&path, &state)?;
        }
        Ok(Self { path, state })
    }
    fn recover_native(task: &mut Task) {
        LiveState::revoke(task);
        task.state = TaskState::Pending;
        task.blocker = Some("Native worker interrupted; ready to resume".into());
    }
    pub fn transaction<T>(
        &mut self,
        operation: impl FnOnce(&mut LiveState) -> Result<T>,
    ) -> Result<T> {
        let mut next = self.state.clone();
        let value = operation(&mut next)?;
        next.refresh_statuses();
        if serde_json::to_vec(&next).unwrap() != serde_json::to_vec(&self.state).unwrap() {
            crate::workflow_graph::save_live(&self.path, &next)?;
        }
        self.state = next;
        Ok(value)
    }
    pub fn import_legacy(
        &mut self,
        records: impl Iterator<Item = crate::delivery_protocol::BuildPlanRecord>,
    ) -> Result<()> {
        if self.state.legacy_imported {
            return Ok(());
        }
        let records: Vec<_> = records.collect();
        self.transaction(|state| {
            for record in records {
                if record.chat.id == "legacy" || record.chat.id.trim().is_empty() {
                    continue;
                }
                let id = identity(&[&state.project_id, &record.chat.id]);
                let s = state.sessions.entry(id.clone()).or_insert(Session {
                    native_process_count: 0,
                    launch_diagnostic: None,
                    goal: record.chat.name.clone(),
                    goals: vec![],
                    execution_request: 0,
                    reasoning_effort: "high".into(),
                    id,
                    chat_id: record.chat.id,
                    name: record.chat.name,
                    scopes: vec![],
                    paused: false,
                    connected_claim_worker: None,
                    execution_task_id: None,
                    execution_scope_ref: None,
                    concurrency: 32,
                    revision: 0,
                    tasks: BTreeMap::new(),
                    questions: BTreeMap::new(),
                    blocked_inputs: BTreeMap::new(),
                    answer_publications: BTreeMap::new(),
                });
                if !s.scopes.contains(&record.manifest.scope_ref) {
                    s.scopes.push(record.manifest.scope_ref);
                }
            }
            state.legacy_imported = true;
            Ok(())
        })
    }
    pub fn reconcile(
        &mut self,
        inputs: Vec<NodeInput>,
        scope_members: &BTreeMap<String, Vec<String>>,
    ) -> Result<()> {
        self.transaction(|state| {
            state.reconcile(inputs, scope_members);
            Ok(())
        })
    }
    pub fn command(&mut self, command: Command) -> Result<serde_json::Value> {
        self.transaction(|state| state.command(command))
    }
}
impl LiveState {
    fn next_id(&mut self, prefix: &str) -> String {
        self.sequence += 1;
        format!("{prefix}-{}", self.sequence)
    }
    fn revoke(task: &mut Task) {
        if let Some(mut a) = task.attempt.take() {
            a.revoked = true;
            task.attempts.push(a);
        }
    }
    /// Registrations are ephemeral capacity; attempts retain worker IDs and evidence.
    fn retire_inactive_workers(&mut self, time: u64) -> usize {
        let active: std::collections::BTreeSet<_> = self
            .sessions
            .values()
            .flat_map(|session| session.tasks.values())
            .filter_map(|task| task.attempt.as_ref())
            .map(|attempt| attempt.worker_id.as_str())
            .collect();
        let completed: std::collections::BTreeSet<_> = self
            .sessions
            .values()
            .flat_map(|session| session.tasks.values())
            .flat_map(|task| task.attempts.iter())
            .map(|attempt| attempt.worker_id.as_str())
            .collect();
        let connected: std::collections::BTreeSet<_> = self
            .sessions
            .values()
            .filter_map(|session| session.connected_claim_worker.as_deref())
            .collect();
        let before = self.workers.len();
        self.workers.retain(|id, worker| {
            if active.contains(id.as_str()) || connected.contains(id.as_str()) {
                return true;
            }
            let native = id.starts_with("ssw-native-");
            // Allow registration and claim in separate transactions. Native IDs
            // are per attempt; connected hosts can reuse their registration.
            let ttl = if native {
                5 * 60 * 1000
            } else {
                24 * 60 * 60 * 1000
            };
            !(native && completed.contains(id.as_str()))
                && time.saturating_sub(worker.last_contact) < ttl
        });
        before - self.workers.len()
    }
    fn refresh_statuses(&mut self) {
        for session in self.sessions.values_mut() {
            session.migrate_goal();
            session.arm_execution();
        }
        let time = now();
        for session in self.sessions.values_mut() {
            for task in session.tasks.values_mut() {
                if task.attempt.as_ref().is_some_and(|a| a.lease_until <= time) {
                    Self::revoke(task);
                    task.state = TaskState::Pending;
                    task.blocker = Some("Worker lease expired; awaiting available worker".into());
                }
            }
        }
        self.retire_inactive_workers(time);
        self.reanalyze_changed_prerequisites();
        for (id, node) in &mut self.nodes {
            if node.status == NodeStatus::Closed {
                continue;
            }
            let tasks: Vec<_> = self
                .sessions
                .values()
                .filter(|s| self.node_owners.get(id).is_none_or(|owner| owner == &s.id))
                .flat_map(|s| s.tasks.values())
                .filter(|t| {
                    t.node_ref.as_deref() == Some(id.as_str())
                        && (t.generation == node.generation || t.needs_evaluation)
                        && t.state != TaskState::Cancelled
                })
                .collect();
            node.status = if tasks.iter().any(|t| t.state == TaskState::Running) {
                NodeStatus::InProgress
            } else if !tasks.is_empty() && tasks.iter().all(|t| t.state == TaskState::Complete) {
                NodeStatus::Closed
            } else {
                NodeStatus::Open
            };
        }
    }
    fn reconcile(&mut self, inputs: Vec<NodeInput>, scope_members: &BTreeMap<String, Vec<String>>) {
        self.scope_members = scope_members.clone();
        // Explicit scope selection or verified design publication determines ownership, not whichever chat
        // happens to contain historical tasks for a canonical node.
        let mut owners: BTreeMap<String, (u64, String)> = BTreeMap::new();
        for (scope, (order, session)) in &self.scope_owners {
            for id in scope_members.get(scope).into_iter().flatten() {
                if owners.get(id).is_none_or(|(previous, _)| previous <= order) {
                    owners.insert(id.clone(), (*order, session.clone()));
                }
            }
        }
        self.node_owners = owners
            .into_iter()
            .map(|(id, (_, owner))| (id, owner))
            .collect();
        for session in self.sessions.values_mut() {
            for task in session.tasks.values_mut() {
                if task
                    .node_ref
                    .as_ref()
                    .and_then(|id| self.node_owners.get(id))
                    .is_some_and(|owner| owner != &session.id)
                    && !matches!(task.state, TaskState::Complete | TaskState::Cancelled)
                {
                    Self::revoke(task);
                    task.state = TaskState::Cancelled;
                }
            }
        }
        let ids: std::collections::BTreeSet<_> = inputs.iter().map(|n| n.id.clone()).collect();
        for input in inputs {
            let previous = self.nodes.get(&input.id);
            let changed = previous.is_some_and(|n| n.input.fingerprint != input.fingerprint);
            // Compare against the last observed source value, not the derived runtime status.
            let own_publication =
                previous.is_some_and(|n| n.published_status == Some(input.status));
            let toggled =
                !own_publication && previous.is_some_and(|n| n.input.status != input.status);
            let reopen = changed || toggled && input.status == NodeStatus::Open;
            let generation = previous.map_or(1, |n| n.generation + u64::from(reopen));
            let status = if !input.evaluation_eligible {
                NodeStatus::Closed
            } else if changed {
                NodeStatus::Open
            } else if toggled {
                input.status
            } else {
                previous.map_or(input.status, |n| n.status)
            };
            let published_status = previous.and_then(|n| {
                if own_publication {
                    None
                } else {
                    n.published_status
                }
            });
            if reopen || toggled && status == NodeStatus::Closed {
                for session in self.sessions.values_mut() {
                    for task in session.tasks.values_mut().filter(|t| {
                        t.node_ref.as_deref() == Some(input.id.as_str())
                            && t.state != TaskState::Cancelled
                    }) {
                        if status == NodeStatus::Closed {
                            Self::revoke(task);
                            task.state = TaskState::Cancelled;
                        } else if task.purpose == "evaluate" {
                            Self::revoke(task);
                            task.generation = generation;
                            task.state = TaskState::Pending;
                            task.needs_evaluation = false;
                        } else {
                            task.needs_evaluation = true;
                        }
                    }
                }
            }
            self.nodes.insert(
                input.id.clone(),
                Node {
                    input,
                    generation,
                    status,
                    published_status,
                },
            );
        }
        for session in self.sessions.values_mut() {
            let members: std::collections::BTreeSet<_> = session
                .scopes
                .iter()
                .flat_map(|s| scope_members.get(s).into_iter().flatten().cloned())
                .collect();
            for task in session.tasks.values_mut() {
                if task
                    .node_ref
                    .as_ref()
                    .is_some_and(|id| !ids.contains(id) || !members.contains(id))
                {
                    Self::revoke(task);
                    task.state = TaskState::Cancelled;
                }
            }
        }
        self.nodes.retain(|id, _| ids.contains(id));
        // A canonical node has one current owner even when chats have overlapping scopes.
        let mut owned: std::collections::BTreeSet<_> = self
            .sessions
            .values()
            .filter(|s| !s.paused || s.connected_claim_worker.is_some())
            .flat_map(|s| {
                s.tasks.values().filter(|t| {
                    t.node_ref
                        .as_ref()
                        .and_then(|id| self.node_owners.get(id))
                        .is_none_or(|owner| owner == &s.id)
                })
            })
            .filter(|t| t.state != TaskState::Cancelled)
            .filter_map(|t| t.node_ref.clone())
            .collect();
        for session in self.sessions.values_mut() {
            let members: std::collections::BTreeSet<_> = session
                .scopes
                .iter()
                .flat_map(|s| scope_members.get(s).into_iter().flatten().cloned())
                .collect();
            for id in members {
                if self
                    .node_owners
                    .get(&id)
                    .is_some_and(|owner| owner != &session.id)
                {
                    continue;
                }
                let Some(node) = self
                    .nodes
                    .get(&id)
                    .filter(|n| n.input.evaluation_eligible && n.status != NodeStatus::Closed)
                else {
                    continue;
                };
                let key = identity(&[&id, "evaluate-current-design"]);
                if let Some(task) = session.tasks.get_mut(&key) {
                    if task.generation != node.generation || task.state == TaskState::Cancelled {
                        Self::revoke(task);
                        task.generation = node.generation;
                        task.state = TaskState::Pending;
                        task.purpose = "evaluate".into();
                        task.needs_evaluation = false;
                        task.blocker = None;
                    }
                    task.label = node.input.label.clone();
                    owned.insert(id.clone());
                } else if owned.insert(id.clone()) {
                    session.tasks.insert(key.clone(),Task {id:key,node_ref:Some(id),goal_ref:None,system_refs:vec![],label:node.input.label.clone(),purpose:"evaluate".into(),scope_of_change:"evaluate-current-design".into(),definition:"Evaluate current Markdown, linked context, and associated task scopes against the implementation".into(),needs_evaluation:false,generation:node.generation,state:TaskState::Pending,depends_on:vec![],attempt:None,attempts:vec![],evidence:vec![],blocker:None});
                }
            }
        }
        self.refresh_statuses();
    }
    fn prerequisite_inputs(&self, session: &Session, task: &Task, source_progress: &str) -> String {
        let mut seen = std::collections::BTreeSet::new();
        let mut pending = task.depends_on.clone();
        let mut dependencies = BTreeMap::new();
        while let Some(id) = pending.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            let dependency = session.tasks.get(&id);
            if let Some(dependency) = dependency {
                pending.extend(dependency.depends_on.clone());
            }
            dependencies.insert(
                id,
                dependency.map(|t| {
                    (
                        t.generation,
                        t.state == TaskState::Complete,
                        t.state == TaskState::Cancelled,
                        t.evidence.len(),
                    )
                }),
            );
        }
        let node = task.node_ref.as_ref().and_then(|id| self.nodes.get(id));
        let input = serde_json::json!({
            "dependencies": dependencies,
            "definition": task.definition,
            "node": node.map(|n| (&n.input.fingerprint, &n.input.linked_context)),
            // Legacy tasks often recorded prerequisites only in prose. Actual source-producing
            // progress in the project invalidates that assessment until edges are reconciled.
            "sourceProgress": if task.depends_on.is_empty() { source_progress } else { "" },
        });
        identity(&[&input.to_string()])
    }
    fn reanalyze_changed_prerequisites(&mut self) {
        let mut updates = vec![];
        let progress: Vec<_> = self
            .sessions
            .values()
            .flat_map(|s| s.tasks.values())
            .filter(|t| t.purpose != "evaluate")
            .flat_map(|t| {
                t.evidence
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| !e.changed_paths.is_empty())
                    .map(move |(index, e)| (&t.id, index, &e.changed_paths))
            })
            .collect();
        let source_progress = identity(&[&serde_json::to_string(&progress).unwrap()]);
        for session in self.sessions.values() {
            for task in session.tasks.values().filter(|t| {
                t.state == TaskState::Blocked
                    || t.state == TaskState::Pending
                        && t.depends_on.iter().any(|id| {
                            session
                                .tasks
                                .get(id)
                                .is_none_or(|d| d.state == TaskState::Cancelled)
                        })
            }) {
                let fingerprint = self.prerequisite_inputs(session, task, &source_progress);
                let previous = session.blocked_inputs.get(&task.id);
                let changed = previous.is_some_and(|saved| saved != &fingerprint);
                let question = session.questions.values().any(|q| {
                    q.task_id == task.id && q.generation == task.generation && q.answer.is_none()
                });
                let can_reanalyze = !session.awaiting_answer_documentation(task)
                    && !session.paused
                    && session.has_active_goals()
                    && !question
                    && task.node_ref.as_ref().is_some_and(|id| {
                        self.nodes.get(id).is_some_and(|n| {
                            n.status != NodeStatus::Closed && n.input.evaluation_eligible
                        }) && self
                            .node_owners
                            .get(id)
                            .is_none_or(|owner| owner == &session.id)
                            && !session
                                .tasks
                                .values()
                                .any(|t| t.node_ref.as_ref() == Some(id) && t.attempt.is_some())
                            && !session.questions.values().any(|q| {
                                q.answer.is_none()
                                    && session.tasks.get(&q.task_id).is_some_and(|t| {
                                        t.node_ref.as_ref() == Some(id)
                                            && t.generation == q.generation
                                            && !matches!(
                                                t.state,
                                                TaskState::Complete | TaskState::Cancelled
                                            )
                                    })
                            })
                    });
                let can_retry_goal = !session.awaiting_answer_documentation(task)
                    && !session.paused
                    && session.has_active_goals()
                    && !question
                    && task.node_ref.is_none()
                    && task.attempt.is_none()
                    && task.depends_on.iter().all(|id| {
                        session
                            .tasks
                            .get(id)
                            .is_some_and(|d| d.state == TaskState::Complete)
                    });
                // Do not consume an invalidation while paused or while the owning node is busy.
                if !changed || can_reanalyze || can_retry_goal {
                    updates.push((
                        session.id.clone(),
                        task.id.clone(),
                        fingerprint,
                        (changed && can_reanalyze).then(|| task.node_ref.clone().unwrap()),
                        changed && can_retry_goal,
                    ));
                }
            }
        }
        let mut nodes: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        for (session, task, fingerprint, node, retry_goal) in updates {
            self.sessions
                .get_mut(&session)
                .unwrap()
                .blocked_inputs
                .insert(task.clone(), fingerprint);
            if retry_goal {
                let task = self
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut(&task)
                    .unwrap();
                task.state = TaskState::Pending;
                task.blocker = None;
            }
            if let Some(node) = node {
                nodes.entry(session).or_default().insert(node);
            }
        }
        for (session, nodes) in nodes {
            let _ = self.queue_node_reanalysis(&session, nodes);
        }
    }
    // Explicit recovery evaluates current source and contract before retrying implementation.
    // Preserve evidence, completed work, running attempts and unanswered questions.
    fn reanalyze_blocked(&mut self, session_id: &str) -> Result<usize> {
        let session = self
            .sessions
            .get(session_id)
            .ok_or_else(|| fail("session not found"))?;
        let refs: std::collections::BTreeSet<_> = session
            .tasks
            .values()
            .filter(|t| {
                t.state == TaskState::Blocked
                    || t.state == TaskState::Pending
                        && t.depends_on.iter().any(|id| {
                            session
                                .tasks
                                .get(id)
                                .is_none_or(|d| d.state == TaskState::Cancelled)
                        })
            })
            .filter_map(|t| t.node_ref.clone())
            .filter(|id| {
                self.node_owners
                    .get(id)
                    .is_none_or(|owner| owner == session_id)
            })
            .collect();
        self.queue_node_reanalysis(session_id, refs)
    }
    fn queue_node_reanalysis(
        &mut self,
        session_id: &str,
        refs: std::collections::BTreeSet<String>,
    ) -> Result<usize> {
        let mut queued = 0;
        for id in refs {
            let Some(node) = self
                .nodes
                .get_mut(&id)
                .filter(|n| n.input.evaluation_eligible && n.status != NodeStatus::Closed)
            else {
                continue;
            };
            let generation = node.generation;
            let label = node.input.label.clone();
            let session = self.sessions.get_mut(session_id).unwrap();
            // A node already being evaluated or implemented is left to its worker.
            if session
                .tasks
                .values()
                .any(|t| t.node_ref.as_deref() == Some(&id) && t.attempt.is_some())
            {
                continue;
            }
            for task in session.tasks.values_mut().filter(|t| {
                t.node_ref.as_deref() == Some(&id)
                    && t.purpose == "implement"
                    && !matches!(t.state, TaskState::Complete | TaskState::Cancelled)
            }) {
                task.needs_evaluation = true;
            }
            let key = identity(&[&id, "evaluate-current-design"]);
            if let Some(task) = session.tasks.get_mut(&key) {
                if task.state == TaskState::Pending {
                    continue;
                }
                task.state = TaskState::Pending;
                task.generation = generation;
                task.needs_evaluation = false;
                task.blocker = None;
                task.depends_on.clear();
            } else {
                session.tasks.insert(key.clone(), Task { id: key, node_ref: Some(id), goal_ref: None,
                    system_refs: vec![], label, purpose: "evaluate".into(), scope_of_change: "evaluate-current-design".into(),
                    definition: "Reanalyze blocked scopes against current source, published context and prior evidence; retain valid task IDs and reconcile obsolete dependencies".into(),
                    needs_evaluation: false, generation, state: TaskState::Pending, depends_on: vec![],
                    attempt: None, attempts: vec![], evidence: vec![], blocker: None });
            }
            session.revision += 1;
            queued += 1;
        }
        Ok(queued)
    }
    fn session(&mut self, id: &str) -> Result<&mut Session> {
        self.sessions
            .get_mut(id)
            .ok_or_else(|| fail("live session not found"))
    }
    fn current_task(&mut self, session: &str, task: &str, attempt: &str) -> Result<&mut Task> {
        let node_ref = self
            .sessions
            .get(session)
            .and_then(|s| s.tasks.get(task))
            .ok_or_else(|| fail("task not found"))?
            .node_ref
            .clone();
        let (generation, status) = if let Some(node_ref) = &node_ref {
            let node = self
                .nodes
                .get(node_ref)
                .ok_or_else(|| fail("target removed"))?;
            (node.generation, node.status)
        } else {
            let t = &self.sessions[session].tasks[task];
            (t.generation, NodeStatus::Open)
        };
        let t = self.session(session)?.tasks.get_mut(task).unwrap();
        let a = t
            .attempt
            .as_ref()
            .ok_or_else(|| fail("attempt no longer owns this task"))?;
        if t.needs_evaluation
            || a.id != attempt
            || a.revoked
            || a.lease_until <= now()
            || a.generation != generation
            || status == NodeStatus::Closed
        {
            return Err(fail("obsolete or expired task attempt"));
        }
        Ok(t)
    }
    fn command(&mut self, command: Command) -> Result<serde_json::Value> {
        self.refresh_statuses();
        let result = match command {
            Command::Open {
                chat_id,
                name,
                goal,
            } => {
                if chat_id.trim().is_empty() || goal.trim().is_empty() || name.trim().is_empty() {
                    return Err(fail(
                        "a controller session needs a stable chat identity and goal",
                    ));
                }
                let id = identity(&[&self.project_id, &chat_id]);
                let s = self.sessions.entry(id.clone()).or_insert(Session {
                    native_process_count: 0,
                    launch_diagnostic: None,
                    goal: goal.clone(),
                    goals: vec![],
                    execution_request: 0,
                    reasoning_effort: "high".into(),
                    id: id.clone(),
                    chat_id,
                    name: name.clone(),
                    scopes: vec![],
                    paused: false,
                    connected_claim_worker: None,
                    execution_task_id: None,
                    execution_scope_ref: None,
                    concurrency: 32,
                    revision: 0,
                    tasks: BTreeMap::new(),
                    questions: BTreeMap::new(),
                    blocked_inputs: BTreeMap::new(),
                    answer_publications: BTreeMap::new(),
                });
                s.name = name;
                s.migrate_goal();
                let goal_id = s.add_goal(goal);
                serde_json::json!({"sessionId":id,"goalId":goal_id})
            }
            // Compatibility: setGoal now adds by default. Destructive goal
            // changes require an explicit target through refocus/replace.
            Command::SetGoal { session_id, goal } | Command::AddGoal { session_id, goal } => {
                if goal.trim().is_empty() {
                    return Err(fail("controller goal is empty"));
                }
                let session = self.session(&session_id)?;
                let goal_id = session.add_goal(goal);
                serde_json::json!({"accepted":true,"goalId":goal_id,"goals":session.goals})
            }
            Command::ListGoals { session_id } => {
                let session = self.session(&session_id)?;
                serde_json::json!({"sessionId":session_id,"goals":session.goals})
            }
            Command::RefocusGoal {
                session_id,
                goal_id,
                goal,
            } => {
                if goal.trim().is_empty() {
                    return Err(fail("refocused goal is empty"));
                }
                let session = self.session(&session_id)?;
                let target = session
                    .goals
                    .iter_mut()
                    .find(|g| g.id == goal_id && g.status == GoalStatus::Active)
                    .ok_or_else(|| fail("refocus requires an existing active goal ID"))?;
                if target.text != goal.trim() {
                    target.history.push(target.text.clone());
                    target.text = goal.trim().into();
                    session.project_goals();
                    session.revision += 1;
                }
                serde_json::json!({"accepted":true,"goalId":goal_id,"goals":session.goals})
            }
            Command::ReplaceGoals {
                session_id,
                goal_ids,
                goal,
            } => {
                if goal.trim().is_empty() || goal_ids.is_empty() {
                    return Err(fail(
                        "replace requires explicit active goal IDs and a nonempty goal",
                    ));
                }
                let session = self.session(&session_id)?;
                if goal_ids.iter().any(|id| {
                    !session
                        .goals
                        .iter()
                        .any(|g| &g.id == id && g.status == GoalStatus::Active)
                }) {
                    return Err(fail("replace targets must be existing active goal IDs"));
                }
                for target in &mut session.goals {
                    if goal_ids.contains(&target.id) {
                        target.status = GoalStatus::Replaced;
                    }
                }
                let goal_id = session.add_goal(goal);
                session.project_goals();
                session.revision += 1;
                serde_json::json!({"accepted":true,"goalId":goal_id,"goals":session.goals})
            }
            Command::CompleteGoal {
                session_id,
                goal_id,
            } => {
                let session = self.session(&session_id)?;
                let target = session
                    .goals
                    .iter_mut()
                    .find(|g| g.id == goal_id && g.status == GoalStatus::Active)
                    .ok_or_else(|| fail("complete requires an existing active goal ID"))?;
                target.status = GoalStatus::Completed;
                session.project_goals();
                session.revision += 1;
                serde_json::json!({"accepted":true,"goals":session.goals})
            }
            Command::AddGoalTask {
                session_id,
                scope_of_change,
                description,
                system_refs,
                depends_on,
            } => {
                if scope_of_change.trim().is_empty() || description.trim().is_empty() {
                    return Err(fail(
                        "a goal task needs a specific scope of change and description",
                    ));
                }
                if system_refs.iter().any(|id| {
                    !self.nodes.get(id).is_some_and(|n| {
                        n.input.element_type.to_lowercase().contains("participant")
                            || n.input.element_type.to_lowercase().ends_with("pool")
                    })
                }) {
                    return Err(fail("system reference is not a current reachable pool"));
                }
                let key = identity(&[&session_id, "goal", &scope_of_change]);
                let s = self.session(&session_id)?;
                if depends_on
                    .iter()
                    .any(|id| !s.tasks.contains_key(id) || id == &key)
                {
                    return Err(fail("goal-task dependency is not an existing earlier task"));
                }
                if let Some(t) = s.tasks.get_mut(&key) {
                    if t.definition != description {
                        t.definition = description;
                        t.generation += 1;
                        if let Some(a) = &mut t.attempt {
                            a.generation = t.generation;
                        }
                        if t.state == TaskState::Complete {
                            t.state = TaskState::Pending;
                        }
                    }
                    t.system_refs = system_refs;
                    t.depends_on = depends_on;
                } else {
                    s.tasks.insert(
                        key.clone(),
                        Task {
                            id: key.clone(),
                            node_ref: None,
                            goal_ref: Some(session_id),
                            system_refs,
                            label: scope_of_change.clone(),
                            purpose: "goal".into(),
                            scope_of_change,
                            definition: description,
                            needs_evaluation: false,
                            generation: 1,
                            state: TaskState::Pending,
                            depends_on,
                            attempt: None,
                            attempts: vec![],
                            evidence: vec![],
                            blocker: None,
                        },
                    );
                }
                s.revision += 1;
                serde_json::json!({"taskId":key})
            }
            Command::Start {
                chat_id,
                name,
                scope_ref,
            } => {
                if chat_id.trim().is_empty()
                    || name.trim().is_empty()
                    || !self.nodes.contains_key(&scope_ref)
                {
                    return Err(fail(
                        "start requires a stable chat identity, name, and reachable scope",
                    ));
                }
                let id = identity(&[&self.project_id, &chat_id]);
                let s = self.sessions.entry(id.clone()).or_insert(Session {
                    native_process_count: 0,
                    launch_diagnostic: None,
                    goal: name.clone(),
                    goals: vec![],
                    execution_request: 0,
                    reasoning_effort: "high".into(),
                    id: id.clone(),
                    chat_id,
                    name: name.clone(),
                    scopes: vec![],
                    paused: false,
                    connected_claim_worker: None,
                    execution_task_id: None,
                    execution_scope_ref: None,
                    concurrency: 32,
                    revision: 0,
                    tasks: BTreeMap::new(),
                    questions: BTreeMap::new(),
                    blocked_inputs: BTreeMap::new(),
                    answer_publications: BTreeMap::new(),
                });
                s.name = name;
                if !s.scopes.contains(&scope_ref) {
                    s.scopes.push(scope_ref.clone());
                }
                s.revision += 1;
                self.sequence += 1;
                self.scope_owners
                    .insert(scope_ref, (self.sequence, id.clone()));
                serde_json::json!({"sessionId":id})
            }
            Command::ReconcileTasks {
                session_id,
                node_ref,
                generation,
                decisions,
                additions,
            } => {
                let node = self
                    .nodes
                    .get(&node_ref)
                    .ok_or_else(|| fail("node not found"))?;
                if node.generation != generation || node.status == NodeStatus::Closed {
                    return Err(fail("node changed since task evaluation"));
                }
                let label = node.input.label.clone();
                let s = self.session(&session_id)?;
                if !s.tasks.values().any(|t| {
                    t.node_ref.as_deref() == Some(node_ref.as_str())
                        && t.purpose == "evaluate"
                        && t.generation == generation
                }) {
                    return Err(fail("node is not owned by this session"));
                }
                let required: std::collections::BTreeSet<_> = s
                    .tasks
                    .values()
                    .filter(|t| {
                        t.node_ref.as_deref() == Some(node_ref.as_str()) && t.needs_evaluation
                    })
                    .map(|t| t.id.clone())
                    .collect();
                let received: std::collections::BTreeSet<_> =
                    decisions.iter().map(|d| d.task_id.clone()).collect();
                if !required.is_subset(&received)
                    || received.iter().any(|id| {
                        !s.tasks.get(id).is_some_and(|t| {
                            t.node_ref.as_deref() == Some(node_ref.as_str())
                                && t.purpose == "implement"
                                && t.state != TaskState::Cancelled
                        })
                    })
                    || decisions.len() != received.len()
                {
                    return Err(fail("evaluate each existing scope of change exactly once"));
                }
                for decision in decisions {
                    let unanswered = s.questions.values().any(|q| {
                        q.task_id == decision.task_id
                            && q.generation == generation
                            && q.answer.is_none()
                    });
                    if let Some(dependencies) = &decision.depends_on {
                        if dependencies.iter().any(|id| {
                            id == &decision.task_id
                                || !s
                                    .tasks
                                    .get(id)
                                    .is_some_and(|t| t.state != TaskState::Cancelled)
                        }) {
                            return Err(fail(
                                "replacement dependencies must be existing non-cancelled tasks other than itself",
                            ));
                        }
                    }
                    let t = s.tasks.get_mut(&decision.task_id).unwrap();
                    t.needs_evaluation = false;
                    if decision.valid {
                        t.generation = generation;
                        if t.state == TaskState::Blocked && !unanswered {
                            t.state = TaskState::Pending;
                            t.blocker = None;
                        }
                        if let Some(dependencies) = decision.depends_on {
                            t.depends_on = dependencies;
                        }
                        if let Some(description) = decision.description {
                            t.definition = description;
                        }
                        if let Some(a) = &mut t.attempt {
                            a.generation = generation;
                        }
                    } else {
                        Self::revoke(t);
                        t.state = TaskState::Cancelled;
                    }
                }
                for mut addition in additions {
                    if addition.scope_of_change.trim().is_empty()
                        || addition.scope_of_change == "evaluate-current-design"
                        || addition.description.trim().is_empty()
                    {
                        return Err(fail(
                            "implementation tasks need a specific scope of change and description",
                        ));
                    }
                    let key = identity(&[&node_ref, &addition.scope_of_change]);
                    if s.tasks
                        .get(&key)
                        .is_some_and(|t| t.state != TaskState::Cancelled)
                    {
                        return Err(fail(
                            "this node/scope of change already has a task; retain its ID",
                        ));
                    }
                    for dependency in &mut addition.depends_on {
                        if !s.tasks.contains_key(dependency) {
                            let Some(id) = s.tasks.values().find_map(|task| {
                                (task.node_ref.as_deref() == Some(node_ref.as_str())
                                    && task.state != TaskState::Cancelled
                                    && task.scope_of_change == *dependency)
                                    .then(|| task.id.clone())
                            }) else {
                                return Err(fail(
                                    "task dependency is not an existing earlier task ID or scope of change",
                                ));
                            };
                            *dependency = id;
                        }
                        if dependency == &key {
                            return Err(fail("task cannot depend on itself"));
                        }
                    }
                    if let Some(t) = s.tasks.get_mut(&key) {
                        t.generation = generation;
                        t.state = TaskState::Pending;
                        t.definition = addition.description;
                        t.needs_evaluation = false;
                        t.depends_on = addition.depends_on;
                    } else {
                        s.tasks.insert(
                            key.clone(),
                            Task {
                                id: key,
                                node_ref: Some(node_ref.clone()),
                                goal_ref: None,
                                system_refs: vec![],
                                label: label.clone(),
                                purpose: "implement".into(),
                                scope_of_change: addition.scope_of_change,
                                definition: addition.description,
                                needs_evaluation: false,
                                generation,
                                state: TaskState::Pending,
                                depends_on: addition.depends_on,
                                attempt: None,
                                attempts: vec![],
                                evidence: vec![],
                                blocker: None,
                            },
                        );
                    }
                }
                s.revision += 1;
                serde_json::json!({"reconciled":true})
            }
            Command::ReanalyzeBlocked { session_id } => {
                let queued = self.reanalyze_blocked(&session_id)?;
                serde_json::json!({"reanalysisQueued": queued})
            }
            Command::RegisterWorker {
                worker_id,
                provider,
                capacity,
                remote,
            } => {
                if worker_id.trim().is_empty()
                    || !["codex", "dot", "local", "claude"].contains(&provider.as_str())
                    || capacity == 0
                    || capacity > 32
                {
                    return Err(fail("invalid worker registration"));
                }
                // Registration describes transport capacity, not proof that remote execution works.
                self.workers.insert(
                    worker_id.clone(),
                    Worker {
                        reasoning_effort: "low".into(),
                        id: worker_id,
                        provider,
                        capacity,
                        remote,
                        last_contact: now(),
                    },
                );
                serde_json::json!({"registered":true})
            }
            Command::AllowConnectedClaim {
                session_id,
                worker_id,
            } => {
                let worker = self
                    .workers
                    .get(&worker_id)
                    .ok_or_else(|| fail("register a connected worker first"))?;
                if worker.remote || worker_id.starts_with("ssw-native-") {
                    return Err(fail("connected claim requires a local host worker"));
                }
                let session = self.session(&session_id)?;
                if !session.paused
                    || session.native_process_count != 0
                    || session.tasks.values().any(|task| task.attempt.is_some())
                {
                    return Err(fail(
                        "connected claim requires a paused session with no active workers",
                    ));
                }
                session.connected_claim_worker = Some(worker_id);
                session.revision += 1;
                serde_json::json!({"allowed":true,"paused":true})
            }
            Command::Claim {
                session_id,
                worker_id,
                task_id,
                scope_ref,
            } => {
                if task_id.is_some() && scope_ref.is_some() {
                    return Err(fail("claim accepts either taskId or scopeRef, not both"));
                }
                let worker = self
                    .workers
                    .get(&worker_id)
                    .ok_or_else(|| fail("register a connected worker first"))?
                    .clone();
                self.workers.get_mut(&worker_id).unwrap().last_contact = now();
                let count = self
                    .sessions
                    .values()
                    .flat_map(|s| s.tasks.values())
                    .filter(|t| t.attempt.as_ref().is_some_and(|a| a.worker_id == worker_id))
                    .count();
                if count >= worker.capacity {
                    return Ok(serde_json::json!({"waiting":"worker at capacity"}));
                }
                let session = self
                    .sessions
                    .get(&session_id)
                    .ok_or_else(|| fail("session not found"))?;
                if !session.has_active_goals() {
                    return Ok(serde_json::json!({"waiting":"no active build goals"}));
                }
                if (session.paused
                    && (session.connected_claim_worker.as_deref() != Some(worker_id.as_str())
                        || worker.remote
                        || session.native_process_count != 0
                        || session.tasks.values().any(|task| task.attempt.is_some())))
                    || session
                        .tasks
                        .values()
                        .filter(|t| {
                            t.attempt
                                .as_ref()
                                .is_some_and(|a| a.phase != "awaiting-evaluation")
                        })
                        .count()
                        >= session.concurrency
                {
                    return Ok(serde_json::json!({"waiting":"session paused or at capacity"}));
                }
                let selected_task = task_id.as_ref().or(session.execution_task_id.as_ref());
                let selected_scope = scope_ref.as_ref().or(session.execution_scope_ref.as_ref());
                if let Some(id) = selected_task {
                    let Some(selected) = session.tasks.get(id) else {
                        return Ok(
                            serde_json::json!({"waiting":"selected work cannot run","blocker":"selected task is not in this session"}),
                        );
                    };
                    if selected.state != TaskState::Pending {
                        let blocker = match selected.state {
                            TaskState::Dispatched | TaskState::Running => {
                                "selected task already has a live claim"
                            }
                            TaskState::Blocked => selected
                                .blocker
                                .as_deref()
                                .unwrap_or("selected task is blocked"),
                            TaskState::Complete => "selected task is already complete",
                            TaskState::Cancelled => {
                                "selected task belongs to stale or superseded work"
                            }
                            TaskState::Pending => unreachable!(),
                        };
                        return Ok(
                            serde_json::json!({"waiting":"selected work cannot run","blocker":blocker}),
                        );
                    }
                    if selected.needs_evaluation {
                        return Ok(
                            serde_json::json!({"waiting":"selected work cannot run","blocker":"selected task requires design evaluation before execution"}),
                        );
                    }
                    if let Some(dependency) = selected.depends_on.iter().find(|id| {
                        !session
                            .tasks
                            .get(*id)
                            .is_some_and(|task| task.state == TaskState::Complete)
                    }) {
                        return Ok(
                            serde_json::json!({"waiting":"selected work cannot run","blocker":format!("dependency {dependency} is not complete")}),
                        );
                    }
                }
                let task = session
                    .tasks
                    .values()
                    .find(|t| {
                        t.state == TaskState::Pending
                            && !session.awaiting_answer_documentation(t)
                            && !t.needs_evaluation
                            && selected_task.is_none_or(|id| t.id == *id)
                            && selected_scope.is_none_or(|scope| {
                                t.node_ref.as_deref() == Some(scope.as_str())
                                    || t.node_ref.as_ref().is_some_and(|node| {
                                        self.scope_members
                                            .get(scope)
                                            .is_some_and(|members| members.contains(node))
                                    })
                                    || t.system_refs.iter().any(|id| id == scope)
                            })
                            && t.depends_on.iter().all(|id| {
                                session
                                    .tasks
                                    .get(id)
                                    .is_some_and(|d| d.state == TaskState::Complete)
                            })
                    })
                    .map(|t| t.id.clone());
                if let Some(id) = task {
                    let attempt_id = self.next_id("attempt");
                    let s = self.session(&session_id)?;
                    s.connected_claim_worker = None;
                    let t = s.tasks.get_mut(&id).unwrap();
                    t.attempt = Some(Attempt {
                        id: attempt_id,
                        worker_id,
                        provider: worker.provider,
                        generation: t.generation,
                        lease_until: now() + 15 * 60 * 1000,
                        phase: "dispatched".into(),
                        activity: "Awaiting execution acknowledgement".into(),
                        last_event: now(),
                        revoked: false,
                        stop_acknowledged: false,
                        acknowledged: false,
                    });
                    t.state = TaskState::Dispatched;
                    t.blocker = None;
                    s.revision += 1;
                    let task = t.clone();
                    let goal = s.goal.clone();
                    let goals = s.goals.clone();
                    let related_tasks:Vec<_>=s.tasks.values().filter(|related|related.node_ref==task.node_ref && related.node_ref.is_some() && related.purpose=="implement" && related.state!=TaskState::Cancelled).map(|related|serde_json::json!({"id":related.id,"purpose":related.purpose,"scopeOfChange":related.scope_of_change,"definition":related.definition,"state":related.state,"generation":related.generation,"needsEvaluation":related.needs_evaluation,"dependsOn":related.depends_on,"blocker":related.blocker,"evidence":related.evidence})).collect();
                    let questions: Vec<_> = self
                        .sessions
                        .values()
                        .flat_map(|session| {
                            session.questions.values().filter(|q| {
                                if q.answer.is_some() {
                                    q.node_ref.is_some() && q.node_ref == task.node_ref
                                        || q.node_ref.is_none() && session.id == session_id
                                } else {
                                    session.id == session_id
                                        && q.task_id == task.id
                                        && q.generation == task.generation
                                }
                            })
                        })
                        .cloned()
                        .collect();
                    let node = task
                        .node_ref
                        .as_ref()
                        .and_then(|id| self.nodes.get(id))
                        .cloned();
                    let systems: Vec<_> = task
                        .system_refs
                        .iter()
                        .filter_map(|id| self.nodes.get(id).cloned())
                        .collect();
                    serde_json::json!({"task":task,"node":node,"goal":goal,"goals":goals,"systems":systems,"questions":questions,"relatedTasks":related_tasks})
                } else {
                    let blocker = if selected_scope.is_some() {
                        "selected scope has no dependency-ready unfinished task"
                    } else {
                        "no dependency-ready tasks"
                    };
                    serde_json::json!({"waiting":"selected work cannot run","blocker":blocker})
                }
            }
            Command::Activity {
                session_id,
                task_id,
                attempt_id,
                phase,
                message,
            } => {
                if !["authoring", "checking", "integrating", "evaluating"].contains(&phase.as_str())
                {
                    return Err(fail("invalid execution phase"));
                }
                let t = self.current_task(&session_id, &task_id, &attempt_id)?;
                let a = t.attempt.as_mut().unwrap();
                a.acknowledged = true;
                a.phase = phase;
                a.activity = message;
                a.last_event = now();
                a.lease_until = now() + 15 * 60 * 1000;
                t.state = TaskState::Running;
                serde_json::json!({"accepted":true})
            }
            Command::Result {
                session_id,
                task_id,
                attempt_id,
                outcome,
                summary,
                checks,
                changed_paths,
            } => {
                if !["satisfied", "needsWork", "failed", "cancelled"].contains(&outcome.as_str())
                    || summary.trim().is_empty()
                {
                    return Err(fail("result needs an outcome and concise evidence"));
                }
                if outcome == "satisfied" && checks.is_empty() {
                    return Err(fail(
                        "satisfied behavior requires focused evidence, not source existence",
                    ));
                }
                for path in &changed_paths {
                    if path.is_empty()
                        || path.contains('\\')
                        || std::path::Path::new(path)
                            .components()
                            .any(|c| !matches!(c, std::path::Component::Normal(_)))
                    {
                        return Err(fail("changed paths must be project-relative"));
                    }
                }
                let t = self.current_task(&session_id, &task_id, &attempt_id)?;
                if !t.attempt.as_ref().unwrap().acknowledged {
                    return Err(fail("execution has not been acknowledged"));
                }
                if outcome == "satisfied" {
                    t.evidence.push(Evidence {
                        generation: t.generation,
                        summary: summary.clone(),
                        checks,
                        changed_paths,
                    });
                }
                t.attempt.as_mut().unwrap().stop_acknowledged = true;
                Self::revoke(t);
                t.state = match outcome.as_str() {
                    "satisfied" => TaskState::Complete,
                    "needsWork" => TaskState::Pending,
                    "cancelled" => TaskState::Cancelled,
                    _ => TaskState::Blocked,
                };
                if outcome == "needsWork" {
                    return Err(fail(
                        "use reconcileTasks to retain valid scopes, remove invalid scopes, and add specific changes; then finish the evaluation task",
                    ));
                }
                if outcome == "failed" {
                    t.blocker = Some(summary);
                    self.sessions
                        .get_mut(&session_id)
                        .unwrap()
                        .blocked_inputs
                        .remove(&task_id);
                }
                serde_json::json!({"accepted":true})
            }
            Command::Ask {
                session_id,
                task_id,
                attempt_id,
                question,
            } => {
                if question.trim().is_empty() {
                    return Err(fail("question is empty"));
                }
                let node_ref = self
                    .current_task(&session_id, &task_id, &attempt_id)?
                    .node_ref
                    .clone();
                let normalize = |text: &str| {
                    text.split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .to_lowercase()
                };
                let saved_answer = self
                    .sessions
                    .values()
                    .flat_map(|s| s.questions.values())
                    .filter(|q| {
                        q.answer.is_some()
                            && q.node_ref.is_some()
                            && q.node_ref == node_ref
                            && normalize(&q.text) == normalize(&question)
                    })
                    .max_by_key(|q| q.generation)
                    .and_then(|q| q.answer.clone());
                let t = self.current_task(&session_id, &task_id, &attempt_id)?;
                let generation = t.generation;
                let node_ref = t.node_ref.clone();
                t.attempt.as_mut().unwrap().stop_acknowledged = true;
                Self::revoke(t);
                t.state = TaskState::Blocked;
                t.blocker = Some(question.clone());
                let id = identity(&[&task_id, &generation.to_string(), &question]);
                self.session(&session_id)?
                    .questions
                    .entry(id.clone())
                    .and_modify(|q| {
                        if q.answer.is_none() {
                            q.answer = saved_answer.clone();
                        }
                    })
                    .or_insert(Question {
                        id: id.clone(),
                        task_id,
                        node_ref,
                        generation,
                        text: question,
                        answer: saved_answer.clone(),
                    });
                serde_json::json!({"questionId":id,"workerReleased":true,"reusedAnswer":saved_answer.is_some()})
            }
            Command::DeleteQuestion {
                session_id,
                question_id,
            } => {
                let session = self.session(&session_id)?;
                let deleted = session.questions.remove(&question_id).is_some();
                session.answer_publications.remove(&question_id);
                serde_json::json!({"deleted": deleted, "questionId": question_id})
            }
            Command::Answer {
                session_id,
                question_id,
                answer,
            } => {
                if answer.trim().is_empty() {
                    return Err(fail("answer is empty"));
                }
                let s = self.session(&session_id)?;
                let q = s
                    .questions
                    .get_mut(&question_id)
                    .ok_or_else(|| fail("question not found"))?;
                let t = s
                    .tasks
                    .get_mut(&q.task_id)
                    .ok_or_else(|| fail("task removed"))?;
                if let Some(saved) = &q.answer {
                    if saved != &answer {
                        return Err(fail("question already answered"));
                    }
                } else {
                    q.answer = Some(answer);
                }
                if !s
                    .answer_publications
                    .get(&question_id)
                    .is_some_and(|p| p.verified())
                    && !matches!(t.state, TaskState::Complete | TaskState::Cancelled)
                {
                    t.blocker = Some(
                        "Answer saved; waiting for verified schematic documentation publication"
                            .into(),
                    );
                    t.state = TaskState::Blocked;
                }
                serde_json::json!({"accepted":true,"documentationPublished":s.answer_publications.get(&question_id).is_some_and(|p| p.verified())})
            }
            Command::AcknowledgeStop {
                session_id,
                attempt_id,
            } => {
                let s = self.session(&session_id)?;
                let a = s
                    .tasks
                    .values_mut()
                    .flat_map(|t| t.attempts.iter_mut())
                    .find(|a| a.id == attempt_id && a.revoked)
                    .ok_or_else(|| fail("cancelled attempt not found"))?;
                a.stop_acknowledged = true;
                serde_json::json!({"acknowledged":true})
            }
            Command::Execute {
                session_id,
                running,
                task_id,
                scope_ref,
            } => {
                if task_id.is_some() && scope_ref.is_some() {
                    return Err(fail("execute accepts either taskId or scopeRef, not both"));
                }
                let paused = !running;
                if running {
                    let selected = self
                        .sessions
                        .get(&session_id)
                        .ok_or_else(|| fail("live session not found"))?;
                    if let Some(id) = &task_id {
                        let task = selected
                            .tasks
                            .get(id)
                            .ok_or_else(|| fail("selected task is not in this session"))?;
                        if task.state != TaskState::Pending {
                            return Err(fail(match task.state {
                                TaskState::Dispatched | TaskState::Running => {
                                    "selected task already has a live claim"
                                }
                                TaskState::Blocked => task
                                    .blocker
                                    .as_deref()
                                    .unwrap_or("selected task is blocked"),
                                TaskState::Complete => "selected task is already complete",
                                TaskState::Cancelled => {
                                    "selected task belongs to stale or superseded work"
                                }
                                TaskState::Pending => unreachable!(),
                            }));
                        }
                        if task.needs_evaluation {
                            return Err(fail(
                                "selected task requires design evaluation before execution",
                            ));
                        }
                        if let Some(dependency) = task.depends_on.iter().find(|dependency| {
                            !selected
                                .tasks
                                .get(*dependency)
                                .is_some_and(|task| task.state == TaskState::Complete)
                        }) {
                            return Err(fail(&format!(
                                "selected task is blocked by incomplete dependency {dependency}"
                            )));
                        }
                    }
                    if let Some(scope) = &scope_ref {
                        if !self.nodes.contains_key(scope)
                            || !selected.tasks.values().any(|task| {
                                task.node_ref.as_deref() == Some(scope.as_str())
                                    || task.node_ref.as_ref().is_some_and(|node| {
                                        self.scope_members
                                            .get(scope)
                                            .is_some_and(|members| members.contains(node))
                                    })
                                    || task.system_refs.iter().any(|id| id == scope)
                            })
                        {
                            return Err(fail("selected scope has no task in this session"));
                        }
                    }
                    let scopes = self.session(&session_id)?.scopes.clone();
                    self.sequence += 1;
                    for scope in scopes {
                        self.scope_owners
                            .insert(scope, (self.sequence, session_id.clone()));
                    }
                }
                if running && task_id.is_none() && scope_ref.is_none() {
                    self.reanalyze_blocked(&session_id)?;
                }
                let session = self.session(&session_id)?;
                session.paused = paused;
                if running {
                    session.execution_task_id = task_id;
                    session.execution_scope_ref = scope_ref;
                }
                session.connected_claim_worker = None;
                session.execution_request += 1;
                if paused {
                    for t in self
                        .session(&session_id)?
                        .tasks
                        .values_mut()
                        .filter(|t| t.attempt.is_some())
                    {
                        Self::revoke(t);
                        t.state = TaskState::Pending;
                        t.blocker = Some(
                            "Pause requested; remote stop acknowledgement may still be pending"
                                .into(),
                        );
                    }
                }
                serde_json::json!({"paused":paused})
            }
        };
        self.refresh_statuses();
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(id: &str) -> NodeInput {
        NodeInput {
            id: id.into(),
            label: id.into(),
            element_type: "bpmn:Task".into(),
            evaluation_eligible: true,
            diagram: "main.bpmn".into(),
            diagram_revision: "base".into(),
            source_id: id.into(),
            markdown: "Return the designed value".into(),
            fingerprint: "v1".into(),
            status: NodeStatus::Open,
            linked_context: vec![],
        }
    }
    fn setup() -> (tempfile::TempDir, Store, String) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path(), "project").unwrap();
        let members = BTreeMap::from([("A".into(), vec!["A".into(), "B".into(), "C".into()])]);
        store
            .reconcile(vec![input("A"), input("B"), input("C")], &members)
            .unwrap();
        let response = store
            .command(Command::Start {
                chat_id: "chat".into(),
                name: "Design".into(),
                scope_ref: "A".into(),
            })
            .unwrap();
        let id = response["sessionId"].as_str().unwrap().to_string();
        store
            .reconcile(vec![input("A"), input("B"), input("C")], &members)
            .unwrap();
        store
            .command(Command::RegisterWorker {
                worker_id: "worker".into(),
                provider: "local".into(),
                capacity: 32,
                remote: false,
            })
            .unwrap();
        (dir, store, id)
    }
    fn automatic_reanalysis_fixture() -> (tempfile::TempDir, Store, String, String) {
        let (dir, mut store, session) = setup();
        let evaluation = store.state.sessions[&session]
            .tasks
            .values()
            .find(|t| t.node_ref.as_deref() == Some("A"))
            .unwrap()
            .id
            .clone();
        store
            .transaction(|state| {
                let tasks = &mut state.sessions.get_mut(&session).unwrap().tasks;
                for task in tasks.values_mut() {
                    task.state = TaskState::Complete;
                }
                let mut blocked = tasks[&evaluation].clone();
                blocked.id = "blocked".into();
                blocked.purpose = "implement".into();
                blocked.state = TaskState::Blocked;
                blocked.blocker = Some("Prerequisite unavailable".into());
                blocked.depends_on = vec!["prerequisite".into()];
                let mut prerequisite = blocked.clone();
                prerequisite.id = "prerequisite".into();
                prerequisite.node_ref = Some("B".into());
                prerequisite.state = TaskState::Pending;
                prerequisite.depends_on.clear();
                prerequisite.blocker = None;
                tasks.insert(blocked.id.clone(), blocked);
                tasks.insert(prerequisite.id.clone(), prerequisite);
                Ok(())
            })
            .unwrap();
        (dir, store, session, evaluation)
    }

    #[test]
    fn prerequisite_completion_reanalyzes_once_without_execute_and_survives_restart() {
        let (dir, mut store, session, evaluation) = automatic_reanalysis_fixture();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Complete
        );
        store
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut("prerequisite")
                    .unwrap()
                    .state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Pending
        );
        assert!(store.state.sessions[&session].tasks["blocked"].needs_evaluation);
        // Finishing an analysis without a new prerequisite change cannot trigger another analysis.
        store
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut(&evaluation)
                    .unwrap()
                    .state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        drop(store);
        let mut store = Store::open(dir.path(), "project").unwrap();
        store.transaction(|_| Ok(())).unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Complete
        );
    }

    #[test]
    fn automatic_reanalysis_defers_pause_and_busy_nodes_and_preserves_questions() {
        let (_dir, mut store, session, evaluation) = automatic_reanalysis_fixture();
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                s.paused = true;
                s.tasks.get_mut("prerequisite").unwrap().state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Complete
        );
        store
            .transaction(|state| {
                state.sessions.get_mut(&session).unwrap().paused = false;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Pending
        );
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                s.tasks.get_mut(&evaluation).unwrap().state = TaskState::Complete;
                s.questions.insert(
                    "q".into(),
                    Question {
                        id: "q".into(),
                        task_id: "blocked".into(),
                        node_ref: Some("A".into()),
                        generation: 1,
                        text: "Unresolved contract choice".into(),
                        answer: None,
                    },
                );
                s.tasks.get_mut("prerequisite").unwrap().generation += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Complete
        );
        assert_eq!(
            store.state.sessions[&session].tasks["blocked"].state,
            TaskState::Blocked
        );
        assert!(
            store.state.sessions[&session].questions["q"]
                .answer
                .is_none()
        );
    }

    #[test]
    fn automatic_reanalysis_cannot_bypass_a_question_on_the_node_evaluation() {
        let (_dir, mut store, session, evaluation) = automatic_reanalysis_fixture();
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                s.tasks.get_mut(&evaluation).unwrap().state = TaskState::Blocked;
                s.questions.insert(
                    "q".into(),
                    Question {
                        id: "q".into(),
                        task_id: evaluation.clone(),
                        node_ref: Some("A".into()),
                        generation: 1,
                        text: "Unresolved contract choice".into(),
                        answer: None,
                    },
                );
                s.tasks.get_mut("prerequisite").unwrap().state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Blocked
        );
        assert!(
            store.state.sessions[&session].questions["q"]
                .answer
                .is_none()
        );
    }

    #[test]
    fn prerequisite_changes_wait_for_active_node_without_losing_invalidation() {
        let (_dir, mut store, session, evaluation) = automatic_reanalysis_fixture();
        store
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut(&evaluation)
                    .unwrap()
                    .state = TaskState::Pending;
                Ok(())
            })
            .unwrap();
        let context = store
            .command(Command::Claim {
                session_id: session.clone(),
                worker_id: "worker".into(),
                task_id: Some(evaluation.clone()),
                scope_ref: None,
            })
            .unwrap();
        let attempt = context["task"]["attempt"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        activity(&mut store, &session, &evaluation, &attempt);
        store
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut("prerequisite")
                    .unwrap()
                    .state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Running
        );
        store
            .command(Command::Result {
                session_id: session.clone(),
                task_id: evaluation.clone(),
                attempt_id: attempt,
                outcome: "satisfied".into(),
                summary: "Finished earlier source assessment".into(),
                checks: vec!["Source reviewed".into()],
                changed_paths: vec![],
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Pending
        );
    }

    #[test]
    fn direct_goal_work_resumes_when_changed_prerequisites_are_complete() {
        let (_dir, mut store, session, _) = automatic_reanalysis_fixture();
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                let task = s.tasks.get_mut("blocked").unwrap();
                task.node_ref = None;
                task.purpose = "goal".into();
                s.blocked_inputs.clear();
                Ok(())
            })
            .unwrap();
        store
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut("prerequisite")
                    .unwrap()
                    .state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks["blocked"].state,
            TaskState::Pending
        );
        assert!(
            store.state.sessions[&session].tasks["blocked"]
                .blocker
                .is_none()
        );
    }

    #[test]
    fn transitive_and_cancelled_prerequisite_changes_invalidate_assessments() {
        let (_dir, mut store, session, evaluation) = automatic_reanalysis_fixture();
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                let mut root = s.tasks["prerequisite"].clone();
                root.id = "root".into();
                root.node_ref = Some("C".into());
                s.tasks.get_mut("prerequisite").unwrap().depends_on = vec!["root".into()];
                s.tasks.insert(root.id.clone(), root);
                s.blocked_inputs.clear();
                Ok(())
            })
            .unwrap();
        store
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut("root")
                    .unwrap()
                    .state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Pending
        );
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                s.tasks.get_mut(&evaluation).unwrap().state = TaskState::Complete;
                s.tasks.get_mut("root").unwrap().state = TaskState::Cancelled;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Pending
        );
        // Reanalysis never silently removes the actual prerequisite edge.
        assert_eq!(
            store.state.sessions[&session].tasks["blocked"].depends_on,
            vec!["prerequisite"]
        );
    }

    #[test]
    fn legacy_implicit_dependencies_follow_source_progress_not_evaluation_receipts() {
        let (_dir, mut store, session, evaluation) = automatic_reanalysis_fixture();
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                s.tasks.get_mut("blocked").unwrap().depends_on.clear();
                s.blocked_inputs.clear(); // seed the new explicit input set
                Ok(())
            })
            .unwrap();
        store
            .transaction(|state| {
                let s = state.sessions.get_mut(&session).unwrap();
                let eval = s
                    .tasks
                    .values_mut()
                    .find(|t| t.node_ref.as_deref() == Some("C"))
                    .unwrap();
                eval.evidence.push(Evidence {
                    generation: 1,
                    summary: "Source inspected".into(),
                    checks: vec!["Inspected".into()],
                    changed_paths: vec![],
                });
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Complete
        );
        store
            .transaction(|state| {
                let prerequisite = state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .tasks
                    .get_mut("prerequisite")
                    .unwrap();
                prerequisite.state = TaskState::Complete;
                prerequisite.evidence.push(Evidence {
                    generation: 1,
                    summary: "Prerequisite implemented".into(),
                    checks: vec!["Test passed".into()],
                    changed_paths: vec!["src/prerequisite.rs".into()],
                });
                Ok(())
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Pending
        );
    }

    #[test]
    fn blocked_reanalysis_preserves_history_and_requeues_reviewed_scopes() {
        let (_dir, mut store, session) = setup();
        let (evaluation, _) = claim(&mut store, &session);
        let node = store.state.sessions[&session].tasks[&evaluation]
            .node_ref
            .clone()
            .unwrap();
        let generation = store.state.nodes[&node].generation;
        let mut implementation = store.state.sessions[&session].tasks[&evaluation].clone();
        implementation.id = "implementation".into();
        implementation.purpose = "implement".into();
        implementation.scope_of_change = "Implement current contract".into();
        implementation.attempt = None;
        implementation.state = TaskState::Blocked;
        implementation.blocker = Some("Old disk failure".into());
        {
            let tasks = &mut store.state.sessions.get_mut(&session).unwrap().tasks;
            let eval = tasks.get_mut(&evaluation).unwrap();
            eval.attempt = None;
            eval.state = TaskState::Complete;
            tasks.insert(implementation.id.clone(), implementation);
        }
        let command = || Command::ReanalyzeBlocked {
            session_id: session.clone(),
        };
        assert_eq!(store.command(command()).unwrap()["reanalysisQueued"], 1);
        assert_eq!(store.command(command()).unwrap()["reanalysisQueued"], 0);
        assert!(store.state.sessions[&session].tasks["implementation"].needs_evaluation);
        assert_eq!(
            store.state.sessions[&session].tasks[&evaluation].state,
            TaskState::Pending
        );
        store
            .command(Command::ReconcileTasks {
                session_id: session.clone(),
                node_ref: node.clone(),
                generation,
                decisions: vec![TaskDecision {
                    task_id: "implementation".into(),
                    valid: true,
                    description: None,
                    depends_on: None,
                }],
                additions: vec![],
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks["implementation"].state,
            TaskState::Pending
        );
        assert!(
            store.state.sessions[&session].tasks["implementation"]
                .blocker
                .is_none()
        );
        // A real unanswered question survives recovery and prevents automatic implementation retries.
        {
            let s = store.state.sessions.get_mut(&session).unwrap();
            s.tasks.get_mut("implementation").unwrap().state = TaskState::Blocked;
            s.questions.insert(
                "question".into(),
                Question {
                    id: "question".into(),
                    task_id: "implementation".into(),
                    node_ref: Some(node.clone()),
                    generation,
                    text: "Unresolved contract conflict".into(),
                    answer: None,
                },
            );
        }
        store.command(command()).unwrap();
        store
            .command(Command::ReconcileTasks {
                session_id: session.clone(),
                node_ref: node,
                generation,
                decisions: vec![TaskDecision {
                    task_id: "implementation".into(),
                    valid: true,
                    description: None,
                    depends_on: None,
                }],
                additions: vec![],
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks["implementation"].state,
            TaskState::Blocked
        );
        assert!(
            store.state.sessions[&session].questions["question"]
                .answer
                .is_none()
        );
    }

    #[test]
    fn worker_retirement_preserves_history_and_active_registrations() {
        let (_dir, mut store, session) = setup();
        let (task, _) = claim(&mut store, &session);
        let active = "ssw-native-active".to_string();
        store
            .state
            .sessions
            .get_mut(&session)
            .unwrap()
            .tasks
            .get_mut(&task)
            .unwrap()
            .attempt
            .as_mut()
            .unwrap()
            .worker_id = active.clone();
        let mut historical = store.state.sessions[&session].tasks[&task]
            .attempt
            .clone()
            .unwrap();
        historical.worker_id = "ssw-native-completed".into();
        store
            .state
            .sessions
            .get_mut(&session)
            .unwrap()
            .tasks
            .get_mut(&task)
            .unwrap()
            .attempts
            .push(historical);
        for id in [
            &active,
            "ssw-native-completed",
            "ssw-native-abandoned",
            "ssw-native-fresh",
            "connected-old",
            "connected-reserved",
        ] {
            store.state.workers.insert(
                id.to_string(),
                Worker {
                    reasoning_effort: "low".into(),
                    id: id.into(),
                    provider: "local".into(),
                    capacity: 1,
                    remote: false,
                    last_contact: if id == "ssw-native-fresh" || id == "ssw-native-completed" {
                        now()
                    } else {
                        0
                    },
                },
            );
        }
        store
            .state
            .sessions
            .get_mut(&session)
            .unwrap()
            .connected_claim_worker = Some("connected-reserved".into());
        let sessions = serde_json::to_value(&store.state.sessions).unwrap();
        assert_eq!(store.state.retire_inactive_workers(now()), 3);
        assert!(store.state.workers.contains_key(&active));
        assert!(store.state.workers.contains_key("ssw-native-fresh"));
        assert!(store.state.workers.contains_key("connected-reserved"));
        assert_eq!(
            serde_json::to_value(&store.state.sessions).unwrap(),
            sessions
        );
        assert_eq!(store.state.retire_inactive_workers(now()), 0);
    }

    #[test]
    fn opening_store_persists_accumulated_worker_cleanup() {
        let (dir, mut store, _) = setup();
        let mut worker = store.state.workers["worker"].clone();
        worker.id = "ssw-native-abandoned".into();
        worker.last_contact = 0;
        store.state.workers.insert(worker.id.clone(), worker);
        crate::workflow_graph::save_live(&store.path, &store.state).unwrap();
        let before = serde_json::to_value(&store.state.sessions).unwrap();
        let reopened = Store::open(dir.path(), "project").unwrap();
        assert!(!reopened.state.workers.contains_key("ssw-native-abandoned"));
        let disk = crate::workflow_graph::load_live(&store.path)
            .unwrap()
            .unwrap();
        assert!(!disk.workers.contains_key("ssw-native-abandoned"));
        assert_eq!(serde_json::to_value(&disk.sessions).unwrap(), before);
    }

    #[test]
    fn goals_precede_design_and_publication_creates_work_without_execute() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = Store::open(directory.path(), "project").unwrap();
        let opened = store
            .command(Command::Open {
                chat_id: "early".into(),
                name: "Future feature".into(),
                goal: "Build the documented runtime".into(),
            })
            .unwrap();
        let id = opened["sessionId"].as_str().unwrap().to_string();
        store
            .command(Command::AddGoal {
                session_id: id.clone(),
                goal: "Execute the core system tests and report gaps".into(),
            })
            .unwrap();
        assert!(store.state.nodes.is_empty());
        assert!(store.state.sessions[&id].tasks.is_empty());
        assert!(store.state.sessions[&id].execution_request > 0);
        let original_goals = store.state.sessions[&id]
            .goals
            .iter()
            .map(|g| g.id.clone())
            .collect::<Vec<_>>();
        store
            .command(Command::RegisterWorker {
                worker_id: "early-worker".into(),
                provider: "local".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        assert!(
            store
                .command(Command::Claim {
                    session_id: id.clone(),
                    worker_id: "early-worker".into(),
                    task_id: None,
                    scope_ref: None
                })
                .unwrap()
                .get("task")
                .is_none()
        );
        // Design publication supplies its real scope; no Execute command occurs.
        let scopes = BTreeMap::from([("A".into(), vec!["A".into()])]);
        store.reconcile(vec![input("A")], &scopes).unwrap();
        store
            .command(Command::Start {
                chat_id: "early".into(),
                name: "Future feature".into(),
                scope_ref: "A".into(),
            })
            .unwrap();
        store.reconcile(vec![input("A")], &scopes).unwrap();
        let context = store
            .command(Command::Claim {
                session_id: id.clone(),
                worker_id: "early-worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(context["task"]["purpose"], "evaluate");
        assert_eq!(context["goals"].as_array().unwrap().len(), 2);
        let task = context["task"]["id"].as_str().unwrap().to_string();
        let attempt = context["task"]["attempt"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        activity(&mut store, &id, &task, &attempt);
        store
            .command(Command::ReconcileTasks {
                session_id: id.clone(),
                node_ref: "A".into(),
                generation: 1,
                decisions: vec![],
                additions: vec![ScopedTask {
                    scope_of_change: "Implement the documented value".into(),
                    description: "Return the specified value".into(),
                    depends_on: vec![],
                }],
            })
            .unwrap();
        store
            .command(Command::Result {
                session_id: id.clone(),
                task_id: task,
                attempt_id: attempt,
                outcome: "satisfied".into(),
                summary: "Compared documented flow to source".into(),
                checks: vec!["Identified a documented implementation gap".into()],
                changed_paths: vec![],
            })
            .unwrap();
        let implementation = store
            .command(Command::Claim {
                session_id: id.clone(),
                worker_id: "early-worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(implementation["task"]["purpose"], "implement");
        assert_eq!(
            store.state.sessions[&id]
                .goals
                .iter()
                .map(|g| g.id.clone())
                .collect::<Vec<_>>(),
            original_goals
        );
    }

    #[test]
    fn adding_early_goals_respects_an_explicit_pause() {
        let (_directory, mut store, id) = setup();
        store
            .command(Command::Execute {
                session_id: id.clone(),
                running: false,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let request = store.state.sessions[&id].execution_request;
        store
            .command(Command::AddGoal {
                session_id: id.clone(),
                goal: "Run tests after design".into(),
            })
            .unwrap();
        assert!(store.state.sessions[&id].paused);
        assert_eq!(store.state.sessions[&id].execution_request, request);
    }

    #[test]
    fn goals_are_additive_listable_and_preserve_active_work_across_restart() {
        let (directory, mut store, id) = setup();
        let (task_id, attempt_id) = claim(&mut store, &id);
        let original = store.state.sessions[&id].goals[0].id.clone();
        let add = store
            .command(Command::AddGoal {
                session_id: id.clone(),
                goal: "Run sponsor tests".into(),
            })
            .unwrap();
        let test_goal = add["goalId"].as_str().unwrap().to_string();
        // Both the compatibility setter and repeated open must preserve goals.
        store
            .command(Command::SetGoal {
                session_id: id.clone(),
                goal: "Build storage".into(),
            })
            .unwrap();
        store
            .command(Command::Open {
                chat_id: "chat".into(),
                name: "Build and test".into(),
                goal: "Run sponsor tests".into(),
            })
            .unwrap();
        let listed = store
            .command(Command::ListGoals {
                session_id: id.clone(),
            })
            .unwrap();
        assert_eq!(listed["goals"].as_array().unwrap().len(), 3);
        assert_eq!(listed["goals"][0]["id"], original);
        let current = &store.state.sessions[&id];
        assert!(!current.paused);
        assert_eq!(
            current.tasks[&task_id].attempt.as_ref().unwrap().id,
            attempt_id
        );
        assert!(
            current.goal.contains("Run sponsor tests") && current.goal.contains("Build storage")
        );
        let restored = Store::open(directory.path(), "project").unwrap();
        assert_eq!(restored.state.sessions[&id].goals[1].id, test_goal);
        assert_eq!(restored.state.sessions[&id].goals.len(), 3);
    }

    #[test]
    fn explicit_refocus_replace_and_completion_retain_goal_history() {
        let (_directory, mut store, id) = setup();
        let original = store.state.sessions[&id].goals[0].id.clone();
        let test = store
            .command(Command::AddGoal {
                session_id: id.clone(),
                goal: "Run sponsor tests".into(),
            })
            .unwrap()["goalId"]
            .as_str()
            .unwrap()
            .to_string();
        store
            .command(Command::RefocusGoal {
                session_id: id.clone(),
                goal_id: original.clone(),
                goal: "Finish storage core".into(),
            })
            .unwrap();
        assert_eq!(store.state.sessions[&id].goals[0].history, vec!["Design"]);
        assert!(store.state.sessions[&id].goal.contains("Run sponsor tests"));
        assert!(
            store
                .command(Command::ReplaceGoals {
                    session_id: id.clone(),
                    goal_ids: vec![],
                    goal: "Only birth".into()
                })
                .is_err()
        );
        let before = store.state.sessions[&id].goal.clone();
        assert!(
            store
                .command(Command::ReplaceGoals {
                    session_id: id.clone(),
                    goal_ids: vec![original.clone(), "missing".into()],
                    goal: "Only birth".into()
                })
                .is_err()
        );
        assert_eq!(store.state.sessions[&id].goal, before);
        store
            .command(Command::ReplaceGoals {
                session_id: id.clone(),
                goal_ids: vec![original],
                goal: "Finish birth".into(),
            })
            .unwrap();
        let current = &store.state.sessions[&id];
        assert_eq!(current.goals[0].status, GoalStatus::Replaced);
        assert!(!current.goal.contains("Finish storage core"));
        assert!(
            current.goal.contains("Run sponsor tests") && current.goal.contains("Finish birth")
        );
        store
            .command(Command::CompleteGoal {
                session_id: id.clone(),
                goal_id: test,
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&id].goals[1].status,
            GoalStatus::Completed
        );
        assert_eq!(store.state.sessions[&id].goal, "Finish birth");
        assert!(!store.state.sessions[&id].paused);
    }

    #[test]
    fn completing_last_goal_waits_without_cancelling_tasks_and_addition_resumes() {
        let (_directory, mut store, id) = setup();
        let goal = store.state.sessions[&id].goals[0].id.clone();
        let tasks = store.state.sessions[&id].tasks.len();
        store
            .command(Command::CompleteGoal {
                session_id: id.clone(),
                goal_id: goal,
            })
            .unwrap();
        let response = store
            .command(Command::Claim {
                session_id: id.clone(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(response["waiting"], "no active build goals");
        assert_eq!(store.state.sessions[&id].tasks.len(), tasks);
        assert!(!store.state.sessions[&id].paused);
        store
            .command(Command::AddGoal {
                session_id: id.clone(),
                goal: "Continue storage".into(),
            })
            .unwrap();
        let response = store
            .command(Command::Claim {
                session_id: id,
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert!(response.get("task").is_some());
    }

    #[test]
    fn legacy_single_goal_migrates_without_losing_text_or_tasks() {
        let (_directory, store, id) = setup();
        let mut json = serde_json::to_value(&store.state.sessions[&id]).unwrap();
        json.as_object_mut().unwrap().remove("goals");
        json["goal"] = serde_json::json!("Build birth and execute storage tests");
        let mut session: Session = serde_json::from_value(json).unwrap();
        let task_ids: Vec<_> = session.tasks.keys().cloned().collect();
        session.migrate_goal();
        session.migrate_goal();
        assert_eq!(session.goals.len(), 1);
        assert_eq!(
            session.goals[0].text,
            "Build birth and execute storage tests"
        );
        assert_eq!(session.tasks.keys().cloned().collect::<Vec<_>>(), task_ids);
    }

    fn claim(store: &mut Store, session: &str) -> (String, String) {
        let v = store
            .command(Command::Claim {
                session_id: session.into(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        (
            v["task"]["id"].as_str().unwrap().into(),
            v["task"]["attempt"]["id"].as_str().unwrap().into(),
        )
    }
    fn activity(store: &mut Store, s: &str, t: &str, a: &str) {
        store
            .command(Command::Activity {
                session_id: s.into(),
                task_id: t.into(),
                attempt_id: a.into(),
                phase: "evaluating".into(),
                message: "Checking documented behavior".into(),
            })
            .unwrap();
    }
    #[test]
    fn connected_claim_runs_once_while_automatic_execution_stays_paused() {
        let (_, mut store, id) = setup();
        let execute = |store: &mut Store, running| {
            store
                .command(Command::Execute {
                    session_id: id.clone(),
                    running,
                    task_id: None,
                    scope_ref: None,
                })
                .unwrap()
        };
        let allow = |store: &mut Store, worker_id: &str| {
            store.command(Command::AllowConnectedClaim {
                session_id: id.clone(),
                worker_id: worker_id.into(),
            })
        };
        let try_claim = |store: &mut Store, worker_id: &str| {
            store
                .command(Command::Claim {
                    session_id: id.clone(),
                    worker_id: worker_id.into(),
                    task_id: None,
                    scope_ref: None,
                })
                .unwrap()
        };
        store
            .command(Command::RegisterWorker {
                worker_id: "other".into(),
                provider: "local".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();

        assert!(allow(&mut store, "worker").is_err());
        execute(&mut store, false);
        assert!(allow(&mut store, "unregistered").is_err());
        assert!(try_claim(&mut store, "worker").get("waiting").is_some());
        allow(&mut store, "worker").unwrap();
        assert!(try_claim(&mut store, "other").get("waiting").is_some());
        let (task, attempt) = claim(&mut store, &id);
        assert!(allow(&mut store, "other").is_err());
        activity(&mut store, &id, &task, &attempt);
        store
            .command(Command::Result {
                session_id: id.clone(),
                task_id: task.clone(),
                attempt_id: attempt.clone(),
                outcome: "satisfied".into(),
                summary: "Verified approved read-only check".into(),
                checks: vec!["Observed expected result".into()],
                changed_paths: vec![],
            })
            .unwrap();
        let session = &store.state.sessions[&id];
        assert!(session.paused);
        assert_eq!(session.native_process_count, 0);
        assert_eq!(session.tasks[&task].attempts[0].id, attempt);
        assert_eq!(session.tasks[&task].evidence.len(), 1);
        assert!(try_claim(&mut store, "worker").get("waiting").is_some());

        allow(&mut store, "worker").unwrap();
        let (task, _) = claim(&mut store, &id);
        execute(&mut store, false);
        let stopped = &store.state.sessions[&id].tasks[&task];
        assert_eq!(stopped.state, TaskState::Pending);
        assert!(stopped.attempt.is_none());
        assert!(stopped.attempts[0].revoked);

        allow(&mut store, "worker").unwrap();
        execute(&mut store, false);
        assert!(try_claim(&mut store, "worker").get("waiting").is_some());
        execute(&mut store, true);
        assert!(try_claim(&mut store, "other").get("task").is_some());
    }
    #[test]
    fn scoped_execution_skips_earlier_ready_work_and_reports_precise_blockers() {
        let (_, mut store, session) = setup();
        let tasks: Vec<_> = store.state.sessions[&session]
            .tasks
            .values()
            .map(|task| (task.node_ref.clone().unwrap(), task.id.clone()))
            .collect();
        let wanted = tasks
            .iter()
            .find(|(node, _)| node == "B")
            .unwrap()
            .1
            .clone();
        let unrelated = tasks
            .iter()
            .find(|(node, _)| node == "A")
            .unwrap()
            .1
            .clone();
        let blocked = tasks
            .iter()
            .find(|(node, _)| node == "C")
            .unwrap()
            .1
            .clone();
        store
            .state
            .sessions
            .get_mut(&session)
            .unwrap()
            .tasks
            .get_mut(&blocked)
            .unwrap()
            .depends_on = vec![unrelated.clone()];

        store
            .command(Command::Execute {
                session_id: session.clone(),
                running: true,
                task_id: Some(wanted.clone()),
                scope_ref: None,
            })
            .unwrap();
        let claimed = store
            .command(Command::Claim {
                session_id: session.clone(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(claimed["task"]["id"], wanted);
        let attempt = claimed["task"]["attempt"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            store.state.sessions[&session].tasks[&unrelated].state,
            TaskState::Pending
        );

        let duplicate = store
            .command(Command::Claim {
                session_id: session.clone(),
                worker_id: "worker".into(),
                task_id: Some(wanted.clone()),
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(
            duplicate["blocker"],
            "selected task already has a live claim"
        );

        store
            .command(Command::Execute {
                session_id: session.clone(),
                running: false,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&wanted]
                .attempts
                .last()
                .unwrap()
                .id,
            attempt
        );
        store
            .command(Command::Execute {
                session_id: session.clone(),
                running: true,
                task_id: Some(wanted.clone()),
                scope_ref: None,
            })
            .unwrap();
        let resumed = store
            .command(Command::Claim {
                session_id: session.clone(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(resumed["task"]["id"], wanted);
        assert_ne!(resumed["task"]["attempt"]["id"], attempt);

        store
            .command(Command::Execute {
                session_id: session.clone(),
                running: false,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let dependency = store
            .command(Command::Execute {
                session_id: session.clone(),
                running: true,
                task_id: Some(blocked.clone()),
                scope_ref: None,
            })
            .unwrap_err();
        assert!(dependency.to_string().contains("dependency"));
    }

    #[test]
    fn evaluation_claim_excludes_itself_from_related_implementation_scopes() {
        let (_, mut store, session) = setup();
        let response = store
            .command(Command::Claim {
                session_id: session,
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(response["task"]["purpose"], "evaluate");
        assert_eq!(response["relatedTasks"], serde_json::json!([]));
    }
    #[test]
    fn chat_identity_and_restart_recover_one_queue() {
        let (dir, mut store, id) = setup();
        store
            .command(Command::Start {
                chat_id: "chat".into(),
                name: "Renamed".into(),
                scope_ref: "A".into(),
            })
            .unwrap();
        assert_eq!(store.state.sessions.len(), 1);
        assert_eq!(store.state.sessions[&id].tasks.len(), 3);
        let revision = store.state.sessions[&id].revision;
        let task_ids: Vec<_> = store.state.sessions[&id].tasks.keys().cloned().collect();
        let restored = Store::open(dir.path(), "project").unwrap();
        assert_eq!(restored.state.sessions[&id].tasks.len(), 3);
        assert_eq!(restored.state.sessions[&id].revision, revision);
        assert_eq!(
            restored.state.sessions[&id]
                .tasks
                .keys()
                .cloned()
                .collect::<Vec<_>>(),
            task_ids
        );
        assert!(Store::open(dir.path(), "foreign").is_err());
    }
    #[test]
    fn independent_tasks_execute_concurrently_and_satisfied_nodes_close() {
        let (_, mut store, id) = setup();
        let (a, aa) = claim(&mut store, &id);
        let (b, ba) = claim(&mut store, &id);
        assert_ne!(a, b);
        assert!(
            store
                .state
                .nodes
                .values()
                .all(|n| n.status == NodeStatus::Open)
        );
        activity(&mut store, &id, &a, &aa);
        activity(&mut store, &id, &b, &ba);
        assert_eq!(
            store
                .state
                .nodes
                .values()
                .filter(|n| n.status == NodeStatus::InProgress)
                .count(),
            2
        );
        let node = store.state.sessions[&id].tasks[&a]
            .node_ref
            .clone()
            .unwrap();
        store
            .command(Command::Result {
                session_id: id.clone(),
                task_id: a,
                attempt_id: aa,
                outcome: "satisfied".into(),
                summary: "Already runs as documented".into(),
                checks: vec!["focused behavior check passed".into()],
                changed_paths: vec![],
            })
            .unwrap();
        assert_eq!(store.state.nodes[&node].status, NodeStatus::Closed);
        assert_eq!(
            store
                .state
                .nodes
                .values()
                .filter(|n| n.status == NodeStatus::InProgress)
                .count(),
            1
        );
    }
    #[test]
    fn obsolete_questions_can_be_deleted_durably_without_answering() {
        let (dir, mut store, id) = setup();
        let (task, attempt) = claim(&mut store, &id);
        activity(&mut store, &id, &task, &attempt);
        let result = store
            .command(Command::Ask {
                session_id: id.clone(),
                task_id: task.clone(),
                attempt_id: attempt,
                question: "Obsolete choice?".into(),
            })
            .unwrap();
        let question_id = result["questionId"].as_str().unwrap().to_string();
        store
            .state
            .sessions
            .get_mut(&id)
            .unwrap()
            .answer_publications
            .insert(
                question_id.clone(),
                AnswerPublication {
                    documents: vec![],
                    input_fingerprint: "old".into(),
                    error: Some("old failure".into()),
                },
            );
        let delete = || Command::DeleteQuestion {
            session_id: id.clone(),
            question_id: question_id.clone(),
        };
        assert_eq!(store.command(delete()).unwrap()["deleted"], true);
        assert_eq!(
            store.state.sessions[&id].tasks[&task].state,
            TaskState::Blocked
        );
        assert!(store.state.sessions[&id].answer_publications.is_empty());
        assert_eq!(store.command(delete()).unwrap()["deleted"], false);
        let reopened = Store::open(dir.path(), "project").unwrap();
        assert!(
            !reopened.state.sessions[&id]
                .questions
                .contains_key(&question_id)
        );
        assert!(
            store
                .command(Command::Answer {
                    session_id: id,
                    question_id,
                    answer: "Do not publish".into()
                })
                .is_err()
        );
    }
    #[test]
    fn questions_release_capacity_and_answers_resume_only_current_work() {
        let (_, mut store, id) = setup();
        let (task, attempt) = claim(&mut store, &id);
        activity(&mut store, &id, &task, &attempt);
        let q = store
            .command(Command::Ask {
                session_id: id.clone(),
                task_id: task.clone(),
                attempt_id: attempt,
                question: "Which value?".into(),
            })
            .unwrap()["questionId"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(store.state.sessions[&id].tasks[&task].attempt.is_none());
        let (other, _) = claim(&mut store, &id);
        assert_ne!(other, task);
        store
            .command(Command::Answer {
                session_id: id.clone(),
                question_id: q,
                answer: "The designed input value".into(),
            })
            .unwrap();
        assert_eq!(
            store.state.sessions[&id].tasks[&task].state,
            TaskState::Blocked
        );
    }
    #[test]
    fn design_changes_reject_stale_results_without_interrupting_other_tasks() {
        let (_, mut store, id) = setup();
        let (task, attempt) = claim(&mut store, &id);
        let (other, oa) = claim(&mut store, &id);
        activity(&mut store, &id, &task, &attempt);
        activity(&mut store, &id, &other, &oa);
        let changed = store.state.sessions[&id].tasks[&task]
            .node_ref
            .clone()
            .unwrap();
        let mut inputs = vec![input("A"), input("B"), input("C")];
        inputs
            .iter_mut()
            .find(|n| n.id == changed)
            .unwrap()
            .fingerprint = "v2".into();
        store
            .reconcile(
                inputs,
                &BTreeMap::from([("A".into(), vec!["A".into(), "B".into(), "C".into()])]),
            )
            .unwrap();
        assert!(
            store
                .command(Command::Result {
                    session_id: id.clone(),
                    task_id: task,
                    attempt_id: attempt,
                    outcome: "satisfied".into(),
                    summary: "old".into(),
                    checks: vec!["old".into()],
                    changed_paths: vec![]
                })
                .is_err()
        );
        assert_eq!(
            store.state.sessions[&id].tasks[&other].state,
            TaskState::Running
        );
    }
    #[test]
    fn deletion_and_manual_close_revoke_attempts_without_source_deletion() {
        let (_, mut store, id) = setup();
        let (task, attempt) = claim(&mut store, &id);
        activity(&mut store, &id, &task, &attempt);
        store.reconcile(vec![], &BTreeMap::new()).unwrap();
        assert_eq!(
            store.state.sessions[&id].tasks[&task].state,
            TaskState::Cancelled
        );
    }
    #[test]
    fn no_work_result_requires_evidence_and_lease_expiry_revokes_authority() {
        let (_, mut store, id) = setup();
        let (task, attempt) = claim(&mut store, &id);
        activity(&mut store, &id, &task, &attempt);
        assert!(
            store
                .command(Command::Result {
                    session_id: id.clone(),
                    task_id: task.clone(),
                    attempt_id: attempt.clone(),
                    outcome: "satisfied".into(),
                    summary: "source exists".into(),
                    checks: vec![],
                    changed_paths: vec![]
                })
                .is_err()
        );
        store
            .transaction(|s| {
                s.sessions
                    .get_mut(&id)
                    .unwrap()
                    .tasks
                    .get_mut(&task)
                    .unwrap()
                    .attempt
                    .as_mut()
                    .unwrap()
                    .lease_until = 0;
                Ok(())
            })
            .unwrap();
        assert!(
            store
                .command(Command::Activity {
                    session_id: id,
                    task_id: task,
                    attempt_id: attempt,
                    phase: "authoring".into(),
                    message: "late".into()
                })
                .is_err()
        );
    }
    #[test]
    fn no_duplicate_tasks_on_repeated_refresh_or_overlapping_chat_scope() {
        let (_, mut store, id) = setup();
        let members = BTreeMap::from([("A".into(), vec!["A".into(), "B".into(), "C".into()])]);
        store
            .command(Command::Start {
                chat_id: "another".into(),
                name: "Other".into(),
                scope_ref: "A".into(),
            })
            .unwrap();
        for _ in 0..2 {
            store
                .reconcile(vec![input("A"), input("B"), input("C")], &members)
                .unwrap();
        }
        assert_eq!(
            store
                .state
                .sessions
                .values()
                .flat_map(|s| s.tasks.values())
                .filter(|t| t.state != TaskState::Cancelled)
                .count(),
            3
        );
        assert_eq!(store.state.sessions[&id].tasks.len(), 3);
    }
    #[test]
    fn build_owns_changed_nodes_in_its_chat_not_historical_chat() {
        let (_, mut store, old) = setup();
        let members = BTreeMap::from([("A".into(), vec!["A".into(), "B".into(), "C".into()])]);
        for task in store
            .state
            .sessions
            .get_mut(&old)
            .unwrap()
            .tasks
            .values_mut()
        {
            task.state = TaskState::Complete;
        }
        store
            .command(Command::Execute {
                session_id: old.clone(),
                running: false,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let opened = store
            .command(Command::Start {
                chat_id: "current-design".into(),
                name: "Current design".into(),
                scope_ref: "A".into(),
            })
            .unwrap();
        let current = opened["sessionId"].as_str().unwrap().to_string();
        let mut changed = input("B");
        changed.fingerprint = "changed-design".into();
        store
            .reconcile(vec![input("A"), changed.clone(), input("C")], &members)
            .unwrap();
        store
            .command(Command::Execute {
                session_id: current.clone(),
                running: true,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        store
            .reconcile(vec![input("A"), changed, input("C")], &members)
            .unwrap();
        let evaluation = store.state.sessions[&current]
            .tasks
            .values()
            .find(|t| t.node_ref.as_deref() == Some("B"))
            .unwrap();
        assert_eq!(evaluation.state, TaskState::Pending);
        assert_eq!(evaluation.generation, 2);
        assert_eq!(store.state.node_owners["B"], current);
        // Historical evidence must not close newly changed work.
        assert_eq!(store.state.nodes["B"].status, NodeStatus::Open);
        let (task, attempt) = claim(&mut store, &current);
        store
            .command(Command::Activity {
                session_id: current.clone(),
                task_id: task.clone(),
                attempt_id: attempt,
                phase: "evaluating".into(),
                message: "Evaluating changed node".into(),
            })
            .unwrap();
        let node = store.state.sessions[&current].tasks[&task]
            .node_ref
            .as_ref()
            .unwrap();
        assert_eq!(store.state.nodes[node].status, NodeStatus::InProgress);
        assert!(store.state.sessions[&old].paused);
    }

    #[test]
    fn scopes_survive_valid_updates_and_invalid_scopes_are_removed() {
        let (_, mut store, id) = setup();
        store
            .command(Command::ReconcileTasks {
                session_id: id.clone(),
                node_ref: "A".into(),
                generation: 1,
                decisions: vec![],
                additions: vec![
                    ScopedTask {
                        scope_of_change: "return configured value".into(),
                        description: "Return the configured value".into(),
                        depends_on: vec![],
                    },
                    ScopedTask {
                        scope_of_change: "encode response".into(),
                        description: "Encode the response".into(),
                        depends_on: vec![],
                    },
                ],
            })
            .unwrap();
        let task = identity(&["A", "return configured value"]);
        let invalid = identity(&["A", "encode response"]);
        // Claim until the scoped implementation is active; evaluation tasks may be first.
        let mut attempt = String::new();
        for _ in 0..5 {
            let (t, a) = claim(&mut store, &id);
            if t == task {
                attempt = a;
                break;
            }
        }
        assert!(!attempt.is_empty());
        activity(&mut store, &id, &task, &attempt);
        let mut inputs = vec![input("A"), input("B"), input("C")];
        inputs[0].fingerprint = "v2".into();
        store
            .reconcile(
                inputs,
                &BTreeMap::from([("A".into(), vec!["A".into(), "B".into(), "C".into()])]),
            )
            .unwrap();
        assert_eq!(
            store.state.sessions[&id].tasks[&task].state,
            TaskState::Running
        );
        store
            .command(Command::ReconcileTasks {
                session_id: id.clone(),
                node_ref: "A".into(),
                generation: 2,
                decisions: vec![
                    TaskDecision {
                        depends_on: None,
                        task_id: task.clone(),
                        valid: true,
                        description: Some("Return the newly configured value".into()),
                    },
                    TaskDecision {
                        depends_on: None,
                        task_id: invalid.clone(),
                        valid: false,
                        description: None,
                    },
                ],
                additions: vec![ScopedTask {
                    scope_of_change: "format display name".into(),
                    description: "Use the designed display name".into(),
                    depends_on: vec![],
                }],
            })
            .unwrap();
        let t = &store.state.sessions[&id].tasks[&task];
        assert_eq!(t.attempt.as_ref().unwrap().id, attempt);
        assert_eq!(t.state, TaskState::Running);
        assert_eq!(t.generation, 2);
        assert_eq!(t.definition, "Return the newly configured value");
        assert_eq!(
            store.state.sessions[&id].tasks[&invalid].state,
            TaskState::Cancelled
        );
        assert!(
            store.state.sessions[&id]
                .tasks
                .contains_key(&identity(&["A", "format display name"]))
        );
    }

    #[test]
    fn goal_tasks_do_not_require_a_design_node_and_updates_keep_their_ids() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path(), "project").unwrap();
        let opened = store
            .command(Command::Open {
                chat_id: "controller".into(),
                name: "Object storage".into(),
                goal: "Run the object storage service".into(),
            })
            .unwrap();
        let id = opened["sessionId"].as_str().unwrap().to_string();
        let command = |description: &str| Command::AddGoalTask {
            session_id: id.clone(),
            scope_of_change: "Deploy rustFS".into(),
            description: description.into(),
            system_refs: vec![],
            depends_on: vec![],
        };
        let first = store
            .command(command("Deploy the object store for this goal"))
            .unwrap();
        let second = store
            .command(command("Deploy the agreed rustFS version"))
            .unwrap();
        assert_eq!(first, second);
        store.reconcile(vec![], &BTreeMap::new()).unwrap();
        let session = &store.state.sessions[&id];
        assert_eq!(session.tasks.len(), 1);
        let task = session.tasks.values().next().unwrap();
        assert!(task.node_ref.is_none());
        assert_eq!(task.goal_ref.as_deref(), Some(id.as_str()));
        assert_eq!(session.reasoning_effort, "high");
        assert_eq!(task.state, TaskState::Pending);
        let mut pool = input("pool");
        pool.element_type = "bpmn:Participant".into();
        pool.markdown = "Endpoint: http://rustfs:9000".into();
        pool.status = NodeStatus::Closed;
        store.reconcile(vec![pool], &BTreeMap::new()).unwrap();
        store
            .command(Command::AddGoalTask {
                session_id: id.clone(),
                scope_of_change: "Deploy rustFS".into(),
                description: "Deploy the agreed rustFS version".into(),
                system_refs: vec!["pool".into()],
                depends_on: vec![],
            })
            .unwrap();
        store
            .command(Command::RegisterWorker {
                worker_id: "native".into(),
                provider: "dot".into(),
                capacity: 2,
                remote: true,
            })
            .unwrap();
        let claim = store
            .command(Command::Claim {
                session_id: id.clone(),
                worker_id: "native".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert!(claim["task"]["nodeRef"].is_null());
        assert_eq!(
            claim["systems"][0]["input"]["markdown"],
            "Endpoint: http://rustfs:9000"
        );
        assert_eq!(store.state.workers["native"].reasoning_effort, "low");
    }

    #[test]
    fn upgrade_cleanup_removes_only_broken_legacy_plan_state() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join(".ss/workflows");
        std::fs::create_dir_all(root.join("builds/old")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "cleanup").unwrap();
        for name in ["builds.grafeo", "play.json", "builds/old/manifest.json"] {
            std::fs::write(root.join(name), "broken").unwrap();
        }
        std::fs::write(root.join("sessions.grafeo"), "current live state").unwrap();
        let backup = clear_legacy_plans(dir.path()).unwrap().unwrap();
        assert!(backup.join("builds.grafeo").exists());
        assert!(backup.join("builds/old/manifest.json").exists());
        assert!(!root.join("builds").exists());
        assert!(!root.join("play.json").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("sessions.grafeo")).unwrap(),
            "current live state"
        );
        assert!(clear_legacy_plans(dir.path()).unwrap().is_none());
    }
}

/// Explicit upgrade cleanup: archive broken plan state outside all active loaders.
/// Run before starting the new runtime so no old plan is imported into live sessions.
pub fn clear_legacy_plans(project: &Path) -> Result<Option<PathBuf>> {
    let project = project.canonicalize()?;
    if !project.join(".ss/project-id").is_file() {
        return Err(fail("not an initialized Software Schematic project"));
    }
    if crate::project_runtime::DaemonOwnership::healthy_discovery(&project)?.is_some() {
        return Err(fail("stop the project daemon before clearing old plans"));
    }
    let root = project.join(".ss/workflows");
    let paths: Vec<_> = ["builds.grafeo", "builds", "play.json"]
        .into_iter()
        .map(|name| root.join(name))
        .filter(|path| path.exists())
        .collect();
    if paths.is_empty() {
        return Ok(None);
    }
    let backup = root
        .join("retired-plans")
        .join(format!("{}-{}", now(), std::process::id()));
    std::fs::create_dir_all(&backup)?;
    let mut moved = vec![];
    for path in paths {
        let destination = backup.join(path.file_name().unwrap());
        if let Err(error) = std::fs::rename(&path, &destination) {
            for (from, to) in moved.into_iter().rev() {
                std::fs::rename(from, to)?;
            }
            return Err(error.into());
        }
        moved.push((destination, path));
    }
    Ok(Some(backup))
}
