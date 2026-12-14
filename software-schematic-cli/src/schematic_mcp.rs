use crate::{
    Error, Result as SswResult,
    delivery_protocol::{
        BuildPlanClaimRequest, BuildPlanCompletion, BuildPlanLookup, BuildPlanRecord,
        BuildPlanSummary, BuildPlanWait, BuildRequest, BuildState, BuildUpdate,
        BuildWorkItemContext, CapabilityManifest, CompleteBuildPlanRequest,
        CreateBuildPlanFromIntentRequest, CreateBuildPlanRequest, DELIVERY_PROTOCOL_VERSION,
        DesignWorkspace, DocumentRevision, GeneratedContractSubmission, InterviewRecord,
        ProjectIdentity, ProposalRecord, PublicationOutcome, PublicationReceipt,
        RuntimeWorkspaceSnapshot, SynchronizationRequest, validate_design_workspace,
    },
    schematic_graph::{
        Diagnostic, EntityKind, EntityResult, GraphSnapshot, LoadOptions, ScopeResult,
        SearchResult, SnapshotSummary, VectorReadiness, load_schematic_graph,
        refresh_schematic_graph,
    },
};
use rmcp::{
    Json, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use std::{future::Future, pin::Pin};
use tokio::sync::{Mutex, RwLock};

// MCP includes both text and structured content. Retired native worker rows
// can exceed transport limits even though current session/task data is small.
// Filter only this cloned read view; the durable store and complete history stay
// unchanged. Connected workers remain visible even while idle.
fn compact_live_session_response(
    mut state: crate::live_sessions::LiveState,
) -> crate::live_sessions::LiveState {
    let current: std::collections::BTreeSet<_> = state
        .sessions
        .values()
        .flat_map(|session| session.tasks.values())
        .filter_map(|task| task.attempt.as_ref())
        .map(|attempt| attempt.worker_id.clone())
        .collect();
    state
        .workers
        .retain(|id, _| !id.starts_with("ssw-native-") || current.contains(id));
    state
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EntityRequest {
    pub id: Option<String>,
    pub owner_name: Option<String>,
    pub source_id: Option<String>,
    pub name: Option<String>,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationVerificationRequest {
    pub documents: Vec<DocumentRevision>,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NeighborRequest {
    pub id: String,
    #[serde(default = "default_hops")]
    pub hops: usize,
    #[serde(default)]
    pub relation_types: Vec<String>,
    #[serde(default = "default_direction")]
    pub direction: String,
    #[serde(default)]
    pub entity_kinds: Vec<EntityKind>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub query: String,
    pub owner_name: Option<String>,
    #[serde(default)]
    pub entity_kinds: Vec<EntityKind>,
    pub neighborhood_root: Option<String>,
    #[serde(default = "default_hops")]
    pub max_distance: usize,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScopeRequest {
    pub proposal: String,
    pub root_id: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImplementationContextRequest {
    pub protocol_version: String,
    pub project_id: String,
    pub graph_revision: String,
    pub entity_refs: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProposalLookupRequest {
    pub proposal_id: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProposalWaitRequest {
    pub proposal_id: String,
    pub after_state_revision: u64,
    #[serde(default = "default_wait_ms")]
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildWaitRequest {
    #[serde(default)]
    pub after_request_revision: u64,
    #[serde(default = "default_wait_ms")]
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildStartRequest {
    pub request_id: String,
    pub expected_request_revision: u64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildItemResultRequest {
    pub completion: BuildPlanCompletion,
    pub success: bool,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanIntentOutcome {
    pub candidates: Vec<crate::schematic_graph::PlanScopeCandidate>,
    pub plan: Option<BuildPlanRecord>,
    pub diagnostic: Option<String>,
}

fn default_wait_ms() -> u64 {
    15_000
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LiveCommandRequest {
    #[serde(flatten)]
    pub command: crate::live_sessions::Command,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LiveWaitRequest {
    pub worker_id: Option<String>,
    pub session_id: String,
    pub after_execution_request: Option<u64>,
    pub timeout_ms: Option<u64>,
}

pub trait WorkflowBackend: Send + Sync {
    fn render_live_flow(
        &self,
        request: crate::live_design::FlowImageRequest,
    ) -> Pin<
        Box<
            dyn Future<Output = std::result::Result<crate::live_design::FlowImage, String>>
                + Send
                + '_,
        >,
    >;

    fn edit_live_design(
        &self,
        request: crate::live_design::DesignRequest,
    ) -> Pin<
        Box<
            dyn Future<Output = std::result::Result<crate::live_design::DesignResult, String>>
                + Send
                + '_,
        >,
    >;

    fn live_state(
        &self,
    ) -> Pin<
        Box<
            dyn Future<Output = std::result::Result<crate::live_sessions::LiveState, String>>
                + Send
                + '_,
        >,
    >;
    fn live_command(
        &self,
        command: crate::live_sessions::Command,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<serde_json::Value, String>> + Send + '_>>;

    fn open_design_workspace(
        &self,
    ) -> Pin<
        Box<dyn Future<Output = std::result::Result<RuntimeWorkspaceSnapshot, String>> + Send + '_>,
    >;
    fn save_interview(
        &self,
        record: InterviewRecord,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<InterviewRecord, String>> + Send + '_>>;
    fn submit_proposal(
        &self,
        record: ProposalRecord,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<ProposalRecord, String>> + Send + '_>>;
    fn get_proposal(
        &self,
        id: String,
    ) -> Pin<
        Box<dyn Future<Output = std::result::Result<Option<ProposalRecord>, String>> + Send + '_>,
    >;
    fn cancel_proposal(
        &self,
        id: String,
        expected: u64,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<ProposalRecord, String>> + Send + '_>>;
    fn get_build(
        &self,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<Option<BuildRequest>, String>> + Send + '_>>;
    fn update_build(
        &self,
        update: BuildUpdate,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildRequest, String>> + Send + '_>>;
    fn create_build_plan(
        &self,
        request: CreateBuildPlanRequest,
        scope_ref: Option<String>,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildPlanRecord, String>> + Send + '_>>;
    fn list_build_plans(&self) -> Pin<Box<dyn Future<Output = Vec<BuildPlanSummary>> + Send + '_>>;
    fn get_build_plan(
        &self,
        selector: String,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildPlanRecord, String>> + Send + '_>>;
    fn claim_next_build_item(
        &self,
        request: BuildPlanClaimRequest,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildPlanRecord, String>> + Send + '_>>;
    fn control_build_plan(
        &self,
        request: crate::delivery_protocol::BuildControlRequest,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildPlanRecord, String>> + Send + '_>>;
    fn update_build_permission(
        &self,
        update: crate::delivery_protocol::BuildPermissionUpdate,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildPlanRecord, String>> + Send + '_>>;
    fn build_item_context(
        &self,
        plan_id: String,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildWorkItemContext, String>> + Send + '_>>;
    fn record_build_item(
        &self,
        completion: BuildPlanCompletion,
        success: bool,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildPlanRecord, String>> + Send + '_>>;
    fn complete_build_plan(
        &self,
        request: CompleteBuildPlanRequest,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<BuildPlanRecord, String>> + Send + '_>>;
    fn publish_generated_contract(
        &self,
        submission: GeneratedContractSubmission,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<DocumentRevision, String>> + Send + '_>>;
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImplementationContext {
    pub permission_required_refs: Vec<String>,
    pub grant: crate::delivery_protocol::ImplementationContextGrant,
    pub entities: Vec<crate::schematic_graph::GraphEntity>,
    pub relationships: Vec<crate::schematic_graph::GraphRelation>,
    pub citations: BTreeMap<String, crate::schematic_graph::SourceCitation>,
    pub excluded_entity_refs: Vec<String>,
    pub contract_revision: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GraphRefreshOutcome {
    pub status: GraphRefreshStatus,
    #[serde(default)]
    pub notification_id: Option<u64>,
    #[serde(default)]
    pub affected_paths: Vec<String>,
    pub previous_revision: Option<String>,
    pub active_revision: Option<String>,
    pub diagnostic: Option<String>,
    #[serde(default)]
    pub retrieval_mode: Option<String>,
    #[serde(default)]
    pub embedding_revision: Option<String>,
    #[serde(default)]
    pub vector_readiness: Option<VectorReadiness>,
    #[serde(default)]
    pub vector_diagnostics: Vec<Diagnostic>,
    #[serde(default)]
    pub queued_at_epoch_ms: Option<u128>,
    #[serde(default)]
    pub started_at_epoch_ms: Option<u128>,
    #[serde(default)]
    pub completed_at_epoch_ms: Option<u128>,
    #[serde(default)]
    pub operation_id: Option<String>,
    #[serde(default)]
    pub receipt: Option<PublicationReceipt>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GraphRefreshStatus {
    Queued,
    Processing,
    Updated,
    Unchanged,
    NotRunning,
    Failed,
    Rejected,
}

impl GraphRefreshOutcome {
    pub fn not_running(diagnostic: impl Into<String>) -> Self {
        Self {
            status: GraphRefreshStatus::NotRunning,
            notification_id: None,
            affected_paths: Vec::new(),
            previous_revision: None,
            active_revision: None,
            diagnostic: Some(diagnostic.into()),
            retrieval_mode: None,
            embedding_revision: None,
            vector_readiness: None,
            vector_diagnostics: Vec::new(),
            queued_at_epoch_ms: None,
            started_at_epoch_ms: None,
            completed_at_epoch_ms: Some(now_epoch_ms()),
            operation_id: None,
            receipt: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DocumentChangeKind {
    Replaced,
    Created,
    Renamed,
    Deleted,
}

#[derive(Default)]
struct RefreshCoordinatorState {
    pending: BTreeMap<String, (u64, DocumentChangeKind)>,
    running: bool,
}

struct RefreshCoordinator {
    queue: Mutex<RefreshCoordinatorState>,
    status: RwLock<GraphRefreshOutcome>,
}
fn default_hops() -> usize {
    1
}
fn default_limit() -> usize {
    20
}
fn default_direction() -> String {
    "both".into()
}

fn now_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LiveNodeDefinitionRequest {
    pub node_ref: String,
}

#[derive(Clone)]
pub struct SchematicMcp {
    tool_router: ToolRouter<Self>,
    state: Arc<RwLock<Arc<GraphSnapshot>>>,
    project: PathBuf,
    options: LoadOptions,
    refresh: Arc<RefreshCoordinator>,
    workflow: Arc<RwLock<Option<Arc<dyn WorkflowBackend>>>>,
    name_embedding_jobs: Arc<Mutex<std::collections::BTreeSet<String>>>,
    name_embedding_slots: Arc<tokio::sync::Semaphore>,
    name_source_write_lock: Arc<std::sync::RwLock<Arc<Mutex<()>>>>,
    name_embedding_failures: Arc<Mutex<std::collections::BTreeMap<String, String>>>,
}

impl SchematicMcp {
    pub fn load(project: impl AsRef<Path>, options: LoadOptions) -> SswResult<Self> {
        let project = project.as_ref().canonicalize()?;
        let snapshot = Arc::new(load_schematic_graph(&project, options.clone())?);
        let revision = snapshot.summary.revision.clone();
        let retrieval_mode = snapshot.summary.retrieval_mode.clone();
        let embedding_revision = snapshot.summary.embedding_revision.clone();
        let vector_readiness = snapshot.summary.vector_readiness;
        let vector_diagnostics = snapshot
            .summary
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code.is_vector())
            .cloned()
            .collect();
        Ok(Self {
            name_source_write_lock: Arc::new(std::sync::RwLock::new(Arc::new(Mutex::new(())))),
            name_embedding_slots: Arc::new(tokio::sync::Semaphore::new(1)),
            name_embedding_failures: Arc::new(Mutex::new(std::collections::BTreeMap::new())),
            name_embedding_jobs: Arc::new(Mutex::new(std::collections::BTreeSet::new())),
            tool_router: Self::tool_router(),
            state: Arc::new(RwLock::new(snapshot)),
            project,
            options,
            refresh: Arc::new(RefreshCoordinator {
                queue: Mutex::new(RefreshCoordinatorState::default()),
                status: RwLock::new(GraphRefreshOutcome {
                    status: GraphRefreshStatus::Unchanged,
                    notification_id: None,
                    affected_paths: Vec::new(),
                    previous_revision: Some(revision.clone()),
                    active_revision: Some(revision),
                    diagnostic: None,
                    retrieval_mode: Some(retrieval_mode),
                    embedding_revision: Some(embedding_revision),
                    vector_readiness: Some(vector_readiness),
                    vector_diagnostics,
                    queued_at_epoch_ms: None,
                    started_at_epoch_ms: None,
                    completed_at_epoch_ms: Some(now_epoch_ms()),
                    operation_id: None,
                    receipt: None,
                }),
            }),
            workflow: Arc::new(RwLock::new(None)),
        })
    }

    pub fn attach_document_write_lock(&self, lock: Arc<Mutex<()>>) {
        *self
            .name_source_write_lock
            .write()
            .expect("document lock registry poisoned") = lock;
    }

    pub fn schedule_name_embeddings(&self) {
        let Ok(permit) = self.name_embedding_slots.clone().try_acquire_owned() else {
            return;
        };
        let server = self.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let snapshot = server.state.read().await.clone();
            for (owner, input) in crate::schematic_graph::pending_name_embeddings(&snapshot) {
                // Coalesce the same durable owner/input; a newer input gets its own job.
                let key = format!("{owner}|{}", crate::embedding_document::body_hash(&input));
                server
                    .name_embedding_jobs
                    .lock()
                    .await
                    .retain(|prior| !prior.starts_with(&format!("{owner}|")) || prior == &key);
                if !server.name_embedding_jobs.lock().await.insert(key.clone()) {
                    continue;
                }
                let project = server.project.clone();
                let options = server.options.clone();
                let job_owner = owner.clone();
                let job_input = input.clone();
                let derived = tokio::task::spawn_blocking(move || {
                    crate::schematic_graph::derive_embedding_envelope(
                        &project, &job_owner, &job_input, &options,
                    )
                })
                .await;
                match &derived {
                    Ok(Err(error)) => {
                        server
                            .name_embedding_failures
                            .lock()
                            .await
                            .insert(owner.clone(), error.to_string());
                    }
                    Err(error) => {
                        server
                            .name_embedding_failures
                            .lock()
                            .await
                            .insert(owner.clone(), error.to_string());
                    }
                    _ => {
                        server.name_embedding_failures.lock().await.remove(&owner);
                    }
                }
                if let Ok(Ok(envelope)) = derived {
                    let source_lock = server
                        .name_source_write_lock
                        .read()
                        .expect("document lock registry poisoned")
                        .clone();
                    let _source_guard = source_lock.lock_owned().await;
                    // Read durable sources, rather than relying on a potentially older published snapshot.
                    let project = server.project.clone();
                    let options = server.options.clone();
                    let latest =
                        tokio::task::spawn_blocking(move || load_schematic_graph(project, options))
                            .await;
                    if let Ok(Ok(latest)) = latest
                        && latest
                            .entities
                            .get(&owner)
                            .and_then(crate::schematic_graph::name_embedding_input)
                            .as_deref()
                            == Some(&input)
                    {
                        match crate::schematic_graph::publish_name_embedding(
                            &server.project,
                            &owner,
                            &envelope,
                        )
                        .await
                        {
                            Ok(()) => {
                                server.name_embedding_jobs.lock().await.remove(&key);
                                server
                                    .notify_document_changed(
                                        "main.cmmn",
                                        DocumentChangeKind::Replaced,
                                    )
                                    .await;
                            }
                            Err(error) => {
                                server
                                    .name_embedding_failures
                                    .lock()
                                    .await
                                    .insert(owner.clone(), error.to_string());
                            }
                        }
                    }
                }
                // A later reconciliation must retry failures and superseded publications.
                server.name_embedding_jobs.lock().await.remove(&key);
            }
        });
    }

    pub async fn attach_workflow(&self, backend: Arc<dyn WorkflowBackend>) {
        *self.workflow.write().await = Some(backend);
    }

    async fn workflow_backend(&self) -> std::result::Result<Arc<dyn WorkflowBackend>, String> {
        self.workflow
            .read()
            .await
            .clone()
            .ok_or_else(|| "proposal workflow is unavailable outside the project daemon".into())
    }
    pub async fn live_inventory(
        &self,
    ) -> (
        Vec<crate::live_sessions::NodeInput>,
        std::collections::BTreeMap<String, Vec<String>>,
    ) {
        use crate::live_sessions::{NodeInput, NodeStatus};
        let snapshot = self.state.read().await;
        let mut nodes = Vec::new();
        let mut scopes = std::collections::BTreeMap::new();
        let mut related: std::collections::BTreeMap<
            &str,
            Vec<&crate::schematic_graph::GraphRelation>,
        > = std::collections::BTreeMap::new();
        let mut downward: std::collections::BTreeMap<&str, Vec<&str>> =
            std::collections::BTreeMap::new();
        for relation in &snapshot.relations {
            related.entry(&relation.source).or_default().push(relation);
            if relation.target != relation.source {
                related.entry(&relation.target).or_default().push(relation);
            }
            if matches!(
                relation.relation_type.as_str(),
                "CONTAINS" | "REFERENCES" | "COMPOSES_TO"
            ) {
                downward
                    .entry(&relation.source)
                    .or_default()
                    .push(&relation.target);
            }
        }
        for entity in snapshot
            .entities
            .values()
            .filter(|e| e.kind != crate::schematic_graph::EntityKind::DocumentChunk)
        {
            let Some(citation) = snapshot.source_map.get(&entity.id) else {
                continue;
            };
            let Some(source_id) = citation.source_id.clone() else {
                continue;
            };
            let relations = related.get(entity.id.as_str()).cloned().unwrap_or_default();
            let linked_context: Vec<_> = relations
                .iter()
                .filter_map(|r| {
                    snapshot.entities.get(if r.source == entity.id {
                        &r.target
                    } else {
                        &r.source
                    })
                })
                .take(24)
                .map(|e| format!("{}: {}\n{}", e.id, e.label, e.markdown))
                .collect();
            let fingerprint = crate::content_revision(
                serde_json::to_vec(&(
                    &entity.label,
                    &entity.element_type,
                    &entity.markdown,
                    &relations,
                ))
                .unwrap()
                .as_slice(),
            );
            let status = match entity.implementation_status.map(|s| s.as_str()) {
                Some("open" | "new" | "modify") => NodeStatus::Open,
                Some("in-progress") => NodeStatus::InProgress,
                _ => NodeStatus::Closed,
            };
            nodes.push(NodeInput {
                id: entity.id.clone(),
                label: entity.label.clone(),
                element_type: entity.element_type.clone(),
                evaluation_eligible: entity.kind != EntityKind::Diagram
                    && !matches!(
                        entity
                            .element_type
                            .rsplit(':')
                            .next()
                            .unwrap_or("")
                            .to_lowercase()
                            .as_str(),
                        "definitions" | "process" | "collaboration" | "case" | "caseplanmodel"
                    ),
                diagram: citation.diagram.clone(),
                diagram_revision: snapshot
                    .source_hashes
                    .get(&citation.diagram)
                    .cloned()
                    .unwrap_or_default(),
                source_id,
                markdown: entity.markdown.clone(),
                fingerprint,
                status,
                linked_context,
            });
            let mut seen = std::collections::BTreeSet::new();
            let mut todo = vec![entity.id.clone()];
            while let Some(id) = todo.pop() {
                if !seen.insert(id.clone()) {
                    continue;
                }
                if let Some(children) = downward.get(id.as_str()) {
                    todo.extend(children.iter().map(|id| (*id).to_string()));
                }
            }
            scopes.insert(entity.id.clone(), seen.into_iter().collect());
        }
        (nodes, scopes)
    }

    pub async fn summary(&self) -> SnapshotSummary {
        let snapshot = self.state.read().await.clone();
        let mut summary = snapshot.summary.clone();
        for (owner, message) in self.name_embedding_failures.lock().await.iter() {
            if snapshot.entities.contains_key(owner)
                && crate::schematic_graph::pending_name_embeddings(&snapshot)
                    .iter()
                    .any(|(id, _)| id == owner)
            {
                summary.name_vector_readiness = crate::schematic_graph::VectorReadiness::Degraded;
                summary.vector_readiness = crate::schematic_graph::VectorReadiness::Degraded;
                summary
                    .diagnostics
                    .push(crate::schematic_graph::Diagnostic {
                        code: crate::schematic_graph::DiagnosticCode::NameEmbeddingDerivationFailed,
                        level: "warning".into(),
                        message: format!("name vector for {owner}: {message}"),
                        source: None,
                    });
            }
        }
        summary
    }

    pub async fn resolve_plan_selection(
        &self,
        diagram_path: &str,
        source_id: Option<&str>,
    ) -> crate::Result<crate::schematic_graph::GraphEntity> {
        self.state
            .read()
            .await
            .resolve_plan_selection(diagram_path, source_id)
    }

    pub async fn resolve_plan_intent(
        &self,
        language: &str,
        limit: usize,
    ) -> crate::Result<Vec<crate::schematic_graph::PlanScopeCandidate>> {
        self.state.read().await.resolve_plan_intent(language, limit)
    }

    pub async fn plan_scope(
        &self,
        root_id: &str,
    ) -> crate::Result<crate::schematic_graph::PlanScopeEnvelope> {
        self.state.read().await.plan_scope(root_id)
    }

    pub(crate) async fn plan_scope_with_completion(
        &self,
        record: &crate::delivery_protocol::BuildPlanRecord,
    ) -> crate::Result<crate::schematic_graph::PlanScopeEnvelope> {
        self.state.read().await.plan_scope_with_completion(
            &record.manifest.scope_ref,
            &record.evidence.node_status_transitions,
        )
    }

    pub(crate) async fn completion_source_revision(
        &self,
        record: &crate::delivery_protocol::BuildPlanRecord,
        diagram: &str,
    ) -> crate::Result<String> {
        let snapshot = self.state.read().await;
        let scope = snapshot.plan_scope_with_completion(
            &record.manifest.scope_ref,
            &record.evidence.node_status_transitions,
        )?;
        if scope.scope_contract_revision != record.manifest.scope_contract_revision {
            return Err(crate::Error::Message(
                "scope changed before node status publication".into(),
            ));
        }
        snapshot
            .source_hashes
            .get(diagram)
            .cloned()
            .ok_or_else(|| crate::Error::Message("completion diagram is not published".into()))
    }

    pub async fn plan_context(
        &self,
        entity_refs: &std::collections::BTreeSet<String>,
    ) -> (
        Vec<crate::schematic_graph::GraphEntity>,
        Vec<crate::schematic_graph::GraphRelation>,
        BTreeMap<String, crate::schematic_graph::SourceCitation>,
    ) {
        let snapshot = self.state.read().await;
        let entities = entity_refs
            .iter()
            .filter_map(|id| snapshot.entities.get(id).cloned())
            .collect::<Vec<_>>();
        let relationships = snapshot
            .relations
            .iter()
            .filter(|relation| {
                entity_refs.contains(&relation.source) && entity_refs.contains(&relation.target)
            })
            .cloned()
            .collect::<Vec<_>>();
        let citations = entity_refs
            .iter()
            .filter_map(|id| {
                snapshot
                    .source_map
                    .get(id)
                    .cloned()
                    .map(|citation| (id.clone(), citation))
            })
            .collect();
        (entities, relationships, citations)
    }

    pub async fn build_semantic_context(
        &self,
        focused_id: &str,
        expected_revision: &str,
        allowed_refs: &std::collections::BTreeSet<String>,
    ) -> crate::Result<(Vec<crate::schematic_graph::GraphEntity>, bool, String)> {
        let snapshot = self.state.read().await.clone();
        if snapshot.summary.revision != expected_revision {
            return Err(Error::Message(
                "graph changed while loading build context".into(),
            ));
        }
        let focused = snapshot
            .entities
            .get(focused_id)
            .ok_or_else(|| Error::Message("focused graph node is missing".into()))?;
        let query = format!(
            "{}\n{}",
            focused.label,
            focused.markdown.chars().take(4000).collect::<String>()
        );
        let allowed_refs = allowed_refs.clone();
        let neighborhood = focused_id.to_owned();
        tokio::task::spawn_blocking(move || {
            let matches = snapshot.search(&query, None, &[], Some(&neighborhood), 4, 32)?;
            Ok((
                matches
                    .into_iter()
                    .filter(|hit| allowed_refs.contains(&hit.owner.id))
                    .take(8)
                    .map(|hit| hit.owner)
                    .collect(),
                snapshot.summary.vector_ready,
                snapshot.summary.retrieval_mode.clone(),
            ))
        })
        .await
        .map_err(|error| Error::Message(format!("build context retrieval failed: {error}")))?
    }

    async fn enqueue_refresh(
        &self,
        notification_id: u64,
        path: String,
        change_kind: DocumentChangeKind,
    ) -> GraphRefreshOutcome {
        let queued_at = now_epoch_ms();
        let summary = self.summary().await;
        let previous = summary.revision.clone();
        let vector_diagnostics = summary
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code.is_vector())
            .cloned()
            .collect();
        let mut queue = self.refresh.queue.lock().await;
        queue
            .pending
            .insert(path.clone(), (notification_id, change_kind));
        let outcome = GraphRefreshOutcome {
            status: GraphRefreshStatus::Queued,
            notification_id: Some(notification_id),
            affected_paths: vec![path],
            previous_revision: Some(previous.clone()),
            active_revision: Some(previous),
            diagnostic: None,
            retrieval_mode: Some(summary.retrieval_mode),
            embedding_revision: Some(summary.embedding_revision),
            vector_readiness: Some(summary.vector_readiness),
            vector_diagnostics,
            queued_at_epoch_ms: Some(queued_at),
            started_at_epoch_ms: None,
            completed_at_epoch_ms: None,
            operation_id: Some(format!("sync-{notification_id}")),
            receipt: None,
        };
        *self.refresh.status.write().await = outcome.clone();
        if !queue.running {
            queue.running = true;
            let server = self.clone();
            tokio::spawn(async move { server.run_refresh_worker().await });
        }
        outcome
    }

    /// Queue a durable document change on this runtime's sole refresh
    /// coordinator. The daemon calls this directly; no MCP client is needed.
    pub async fn notify_document_changed(
        &self,
        path: impl Into<String>,
        change_kind: DocumentChangeKind,
    ) -> GraphRefreshOutcome {
        self.enqueue_refresh(
            NEXT_NOTIFICATION_ID.fetch_add(1, Ordering::Relaxed),
            path.into(),
            change_kind,
        )
        .await
    }

    async fn refresh_status(&self) -> GraphRefreshOutcome {
        self.refresh.status.read().await.clone()
    }

    /// Exposes the daemon-owned coordinator state without creating another
    /// graph authority. Browser health and private proxy diagnostics use this
    /// same snapshot.
    pub async fn refresh_status_public(&self) -> GraphRefreshOutcome {
        self.refresh_status().await
    }

    /// Success means the exact authored revisions are in the published graph.
    pub async fn verify_live_documents(
        &self,
        documents: &[crate::delivery_protocol::DocumentRevision],
    ) -> crate::Result<()> {
        // Large projects can take longer than 30s to publish (including queued
        // refreshes). Keep the wait bounded while accommodating observed 38s refreshes.
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            {
                let snapshot = self.state.read().await;
                if documents.iter().all(|document| {
                    snapshot.source_manifest.documents.get(&document.path)
                        == Some(&document.revision)
                }) {
                    return Ok(());
                }
            }
            let outcome = self.refresh_status_public().await;
            let timed_out = tokio::time::Instant::now() >= deadline;
            if matches!(
                outcome.status,
                GraphRefreshStatus::Failed
                    | GraphRefreshStatus::Rejected
                    | GraphRefreshStatus::NotRunning
            ) || timed_out
            {
                return Err(crate::Error::Message(format!(
                    "Design files were saved, but live model publication could not be verified: {}. Do not report completion; read the current model before retrying.",
                    if timed_out {
                        format!(
                            "publication verification timed out after 120 seconds (refresh {:?}); use verify_live_publication to check the saved edits without applying them again{}",
                            outcome.status,
                            outcome
                                .diagnostic
                                .map(|diagnostic| format!("; {diagnostic}"))
                                .unwrap_or_default()
                        )
                    } else {
                        outcome.diagnostic.unwrap_or_else(|| {
                            "published revisions do not match saved revisions".into()
                        })
                    }
                )));
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    }

    async fn run_refresh_worker(self) {
        loop {
            let batch = {
                let mut queue = self.refresh.queue.lock().await;
                if queue.pending.is_empty() {
                    queue.running = false;
                    return;
                }
                std::mem::take(&mut queue.pending)
            };
            let notification_id = batch.values().map(|(id, _)| *id).max();
            let paths = batch.keys().cloned().collect::<Vec<_>>();
            let fallback_reason = batch.values().find_map(|(_, kind)| match kind {
                DocumentChangeKind::Created => {
                    Some("created document requires reachability validation")
                }
                DocumentChangeKind::Renamed => {
                    Some("renamed document requires complete dependency validation")
                }
                DocumentChangeKind::Deleted => {
                    Some("deleted document requires complete dependency validation")
                }
                DocumentChangeKind::Replaced => None,
            });
            let queued_at = self.refresh.status.read().await.queued_at_epoch_ms;
            let summary = self.summary().await;
            let previous = summary.revision.clone();
            let vector_diagnostics = summary
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code.is_vector())
                .cloned()
                .collect();
            *self.refresh.status.write().await = GraphRefreshOutcome {
                status: GraphRefreshStatus::Processing,
                notification_id,
                affected_paths: paths.clone(),
                previous_revision: Some(previous.clone()),
                active_revision: Some(previous.clone()),
                diagnostic: None,
                retrieval_mode: Some(summary.retrieval_mode),
                embedding_revision: Some(summary.embedding_revision),
                vector_readiness: Some(summary.vector_readiness),
                vector_diagnostics,
                queued_at_epoch_ms: queued_at,
                started_at_epoch_ms: Some(now_epoch_ms()),
                completed_at_epoch_ms: None,
                operation_id: notification_id.map(|id| format!("sync-{id}")),
                receipt: None,
            };
            let outcome = self
                .refresh_from_documents(
                    previous,
                    notification_id,
                    paths,
                    queued_at,
                    fallback_reason,
                )
                .await;
            let has_pending = !self.refresh.queue.lock().await.pending.is_empty();
            if !has_pending {
                *self.refresh.status.write().await = outcome;
            }
        }
    }

    async fn refresh_from_documents(
        &self,
        previous: String,
        notification_id: Option<u64>,
        affected_paths: Vec<String>,
        queued_at_epoch_ms: Option<u128>,
        fallback_reason: Option<&'static str>,
    ) -> GraphRefreshOutcome {
        let project = self.project.clone();
        let options = self.options.clone();
        let prior_snapshot = self.state.read().await.clone();
        let prior_summary = prior_snapshot.summary.clone();
        let replacement = tokio::task::spawn_blocking(move || {
            #[cfg(test)]
            std::thread::sleep(options.refresh_delay);
            refresh_schematic_graph(project, options, &prior_snapshot)
        })
        .await
        .map_err(|error| Error::Message(format!("graph refresh task failed: {error}")))
        .and_then(|result| result);
        match replacement {
            Ok(replacement) => {
                let active = replacement.summary.revision.clone();
                let retrieval_mode = replacement.summary.retrieval_mode.clone();
                let embedding_revision = replacement.summary.embedding_revision.clone();
                let vector_readiness = replacement.summary.vector_readiness;
                let vector_diagnostics = replacement
                    .summary
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.code.is_vector())
                    .cloned()
                    .collect::<Vec<_>>();
                let warning = replacement
                    .summary
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| {
                        diagnostic.level == "warning" && !diagnostic.code.is_vector()
                    })
                    .map(|diagnostic| match &diagnostic.source {
                        Some(source) => format!("{source}: {}", diagnostic.message),
                        None => diagnostic.message.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                let diagnostic = match (fallback_reason, warning.is_empty()) {
                    (Some(reason), true) => Some(reason.into()),
                    (Some(reason), false) => Some(format!("{reason}; {warning}")),
                    (None, false) => Some(warning),
                    (None, true) => None,
                };
                let status = if previous == active {
                    GraphRefreshStatus::Unchanged
                } else {
                    GraphRefreshStatus::Updated
                };
                let operation_id = notification_id
                    .map(|id| format!("sync-{id}"))
                    .unwrap_or_else(|| "sync-editor".into());
                let receipt = PublicationReceipt {
                    protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
                    operation_id: operation_id.clone(),
                    source_manifest_revision: replacement.source_manifest.revision.clone(),
                    graph_revision: active.clone(),
                    outcome: if status == GraphRefreshStatus::Unchanged {
                        PublicationOutcome::Unchanged
                    } else if fallback_reason.is_some() {
                        PublicationOutcome::FullFallback
                    } else {
                        PublicationOutcome::Incremental
                    },
                    processed_paths: affected_paths.clone(),
                };
                *self.state.write().await = Arc::new(replacement);
                self.schedule_name_embeddings();
                GraphRefreshOutcome {
                    status,
                    notification_id,
                    affected_paths,
                    previous_revision: Some(previous),
                    active_revision: Some(active),
                    diagnostic,
                    retrieval_mode: Some(retrieval_mode),
                    embedding_revision: Some(embedding_revision),
                    vector_readiness: Some(vector_readiness),
                    vector_diagnostics,
                    queued_at_epoch_ms,
                    started_at_epoch_ms: Some(now_epoch_ms()),
                    completed_at_epoch_ms: Some(now_epoch_ms()),
                    operation_id: Some(operation_id),
                    receipt: Some(receipt),
                }
            }
            Err(error) => {
                let vector_diagnostics = prior_summary
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.code.is_vector())
                    .cloned()
                    .collect();
                GraphRefreshOutcome {
                    status: GraphRefreshStatus::Failed,
                    notification_id,
                    affected_paths,
                    previous_revision: Some(previous.clone()),
                    active_revision: Some(previous),
                    diagnostic: Some(error.to_string()),
                    retrieval_mode: Some(prior_summary.retrieval_mode),
                    embedding_revision: Some(prior_summary.embedding_revision),
                    vector_readiness: Some(prior_summary.vector_readiness),
                    vector_diagnostics,
                    queued_at_epoch_ms,
                    started_at_epoch_ms: Some(now_epoch_ms()),
                    completed_at_epoch_ms: Some(now_epoch_ms()),
                    operation_id: notification_id.map(|id| format!("sync-{id}")),
                    receipt: None,
                }
            }
        }
    }
}

#[tool_router]
impl SchematicMcp {
    #[tool(
        description = "Wait up to 20 seconds for ready work or a Play/build execution request in the current session. Use from native background workers/coordinator, not as a user-facing gate. Returns on ready work, changed execution request, stop, or timeout; no plan or design validation."
    )]
    async fn wait_for_live_work(
        &self,
        Parameters(request): Parameters<LiveWaitRequest>,
    ) -> std::result::Result<Json<serde_json::Value>, String> {
        let backend = self.workflow_backend().await?;
        let deadline = tokio::time::Instant::now()
            + std::time::Duration::from_millis(request.timeout_ms.unwrap_or(15_000).min(20_000));
        loop {
            let state = backend.live_state().await?;
            let session = state
                .sessions
                .get(&request.session_id)
                .ok_or_else(|| "live session not found".to_string())?;
            let paused = session.paused
                && !(request.worker_id.is_some()
                    && request.worker_id == session.connected_claim_worker);
            let ready = !paused
                && session
                    .tasks
                    .values()
                    .filter(|t| t.attempt.is_some())
                    .count()
                    < session.concurrency
                && session.tasks.values().any(|t| {
                    t.state == crate::live_sessions::TaskState::Pending
                        && !t.needs_evaluation
                        && t.depends_on.iter().all(|id| {
                            session.tasks.get(id).is_some_and(|d| {
                                d.state == crate::live_sessions::TaskState::Complete
                            })
                        })
                });
            if paused
                || ready
                || request
                    .after_execution_request
                    .is_some_and(|r| r != session.execution_request)
                || tokio::time::Instant::now() >= deadline
            {
                return Ok(Json(
                    serde_json::json!({"sessionId":session.id,"executionRequest":session.execution_request,"paused":paused,"nativePaused":session.paused,"connectedClaimWorker":session.connected_claim_worker,"ready":ready,"questions":session.questions.values().filter(|q|q.answer.is_none()).collect::<Vec<_>>()}),
                ));
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }

    #[tool(
        description = "Render the actual saved BPMN flow as an SVG image artifact for chat, with diagram revision and green/open, orange/in-progress, white/closed colors. Use after large design changes. This reads saved DI and never gates code execution; unsupported diagrams return a rendering limitation."
    )]
    async fn render_live_flow(
        &self,
        Parameters(request): Parameters<crate::live_design::FlowImageRequest>,
    ) -> std::result::Result<Json<crate::live_design::FlowImage>, String> {
        self.workflow_backend()
            .await?
            .render_live_flow(request)
            .await
            .map(Json)
    }

    #[tool(
        description = "Read the current live node definition before LLM editing: label, type, Markdown, linked context, and published document revisions. Revise with edit_live_design preview, publish with expectedRevisions, and read this node again to verify the result. No filesystem editing."
    )]
    async fn get_live_node_definition(
        &self,
        Parameters(request): Parameters<LiveNodeDefinitionRequest>,
    ) -> std::result::Result<Json<serde_json::Value>, String> {
        let (nodes, _) = self.live_inventory().await;
        let node = nodes
            .into_iter()
            .find(|node| node.id == request.node_ref)
            .ok_or_else(|| "node not found in the published live model".to_string())?;
        let snapshot = self.state.read().await;
        Ok(Json(serde_json::json!({
            "node": node,
            "expectedRevisions": snapshot.source_manifest.documents,
            "graphRevision": snapshot.summary.revision,
        })))
    }

    #[tool(
        description = "Preview/apply typed chat design updates with no browser or web click. First use apply:false with scopeChanges keyed by canonical node reference, each containing concise human design-language behavior changes. Return an outline grouped by node names, never show IDs/revisions/paths/technical jargon in the developer approval. The preview also returns internal document revisions and document revisions; after developer authorization of that named-node outline in chat, use apply:true with those expectedRevisions. Update node labels/Markdown, open/close or remove nodes, create a linked BPMN process from a business-model anchor with named system pool/configuration/steps/flows, add system pools and BPMN tasks, or connect flows. Use addBpmnElement for typed tasks/events/gateways and connectBpmnEdge for sequence/message flows. BPMN process creation and structural node/pool/edge additions or removals automatically require bpmn-auto-layout once per affected diagram before both preview and apply; no separate reset call is needed. The service preserves authored semantic content and attached Markdown during layout. Pools and message flows use collaboration-aware layout; sequence flows remain inside their process, message endpoints must be activities/events/pools in different pools of the same collaboration, and the engine chooses all pool bounds, routes, docking and label geometry. Unsupported diagrams or unavailable/failed engines reject the whole structural transaction before saving; never fall back to custom geometry. Label/Markdown/status-only updates preserve layout. resetBpmnLayout takes diagramRef and optional reflow:true to use bpmn-auto-layout (requires Node.js 22.12+) to automatically arrange processes and collaborations with lanes, nested lanes, expanded/collapsed subprocesses, feedback cycles, self-loops, multiple pools and message flows, retaining empty/black-box pools, docking boundary events on their host activities, and fitting each container; without reflow preserve node centers. Restore default 36px event and 50px gateway sizes, preserve centers and semantic content, and automatically route/dock saved edges without caller geometry. Layout-only resets do not reopen nodes or bind build tasks. All design writes must use this MCP tool; never edit files directly as a fallback. Applied success requires liveModelVerified:true after published revisions match saved revisions. Read the current live model back before reporting completion. Saved edits reopen nodes for evaluation. No raw XML input."
    )]
    async fn edit_live_design(
        &self,
        Parameters(request): Parameters<crate::live_design::DesignRequest>,
    ) -> std::result::Result<Json<crate::live_design::DesignResult>, String> {
        self.workflow_backend()
            .await?
            .edit_live_design(request)
            .await
            .map(Json)
    }

    #[tool(
        description = "Read-only recovery after a saved-but-unverified design edit. Supply the exact saved document revisions, or current expectedRevisions from get_live_node_definition after checking the intended design in readback. Wait up to 120 seconds for those exact revisions in the published graph, and verify they still match disk. Returns liveModelVerified:true only on exact agreement. Does not save files, queue refreshes, start work, or apply edits again; it verifies current publication, not an earlier edit's task binding."
    )]
    async fn verify_live_publication(
        &self,
        Parameters(request): Parameters<PublicationVerificationRequest>,
    ) -> std::result::Result<Json<serde_json::Value>, String> {
        if request.documents.is_empty() {
            return Err("publication verification requires at least one document".into());
        }
        let check_saved = || -> SswResult<()> {
            for document in &request.documents {
                let path = validate_changed_path(&self.project, &document.path)?;
                if durable_document_revision(&self.project, &path)? != document.revision {
                    return Err(Error::Message(format!(
                        "saved revision does not match requested revision for {path}"
                    )));
                }
            }
            Ok(())
        };
        check_saved().map_err(|error| error.to_string())?;
        self.verify_live_documents(&request.documents)
            .await
            .map_err(|error| error.to_string())?;
        // Recheck both under the document lock: a later edit must not turn an
        // earlier published snapshot into a false recovery success.
        let lock = self
            .name_source_write_lock
            .read()
            .map_err(|_| "document lock registry poisoned")?
            .clone();
        let _guard = lock.lock().await;
        check_saved().map_err(|error| error.to_string())?;
        let snapshot = self.state.read().await;
        if request.documents.iter().any(|document| {
            snapshot.source_manifest.documents.get(&document.path) != Some(&document.revision)
        }) {
            return Err("published revisions changed during verification; read the current model before retrying".into());
        }
        Ok(Json(serde_json::json!({
            "liveModelVerified": true,
            "graphRevision": snapshot.summary.revision,
            "documents": request.documents,
        })))
    }

    #[tool(
        description = "Read this project's live chat sessions, node-linked tasks, current and connected workers, and controller questions. Idle historical native workers remain in durable history and are omitted from this live response. Historical plans are read-only and never select work."
    )]
    async fn get_live_sessions(
        &self,
    ) -> std::result::Result<Json<crate::live_sessions::LiveState>, String> {
        self.workflow_backend()
            .await?
            .live_state()
            .await
            .map(compact_live_session_response)
            .map(Json)
    }

    #[tool(
        description = "Open a controller session additively; addGoal (setGoal is an additive compatibility alias); listGoals; refocusGoal by goalId; replaceGoals by explicit goalIds; completeGoal with evidence; addGoalTask without inventing a design node (optional systemRefs must be BPMN pools); start/add design scope; register a connected Codex/Dot/local worker; claim ready tasks; acknowledge actual activity; submit focused results; yield a question; answer from the controller/app; deleteQuestion by sessionId and questionId to remove an obsolete question without answering, publishing documentation, or changing task state; reanalyzeBlocked to recheck blocked node scopes against current source without erasing evidence or unanswered questions; or execute (whole-session running:true also queues bounded blocked-scope reanalysis; running:true starts background workers exactly like Play/$build; running:false stops the session). Claim and execute optionally accept one taskId or scopeRef; omitted selectors preserve whole-session behavior. Opening a node evaluates its Markdown and linked context. Use protocol live-1; no plans or versions."
    )]
    async fn control_live_session(
        &self,
        Parameters(request): Parameters<LiveCommandRequest>,
    ) -> std::result::Result<Json<serde_json::Value>, String> {
        self.workflow_backend()
            .await?
            .live_command(request.command)
            .await
            .map(Json)
    }

    #[tool(
        description = "Discover versioned diagram-delivery capabilities before a design, plan, or build workflow writes anything."
    )]
    async fn get_delivery_capabilities(&self) -> Json<CapabilityManifest> {
        Json(CapabilityManifest {
            delivery_protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
            document_protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
            mcp_protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
            features: vec![
                "changedDocumentSynchronization".into(),
                "publicationReceipts".into(),
                "implementationContext".into(),
                "conditionalDocumentWrites".into(),
                "durableInterviews".into(),
                "liveDiagramProposals".into(),
                "proposalDecisionWaits".into(),
                "guidedDesignWorkspace".into(),
                "liveDesignSessions".into(),
                "automaticBpmnLayout".into(),
                "bpmnCollaborationLayout".into(),
                "chatDesignUpdates".into(),
                "concurrentTaskClaims".into(),
                "controllerQuestions".into(),
                "threeStateNodeLifecycle".into(),
            ],
        })
    }

    #[tool(
        description = "Open or resume this project's browser modeling workspace and return bounded process, selection, interview, and proposal orientation without exposing launch credentials."
    )]
    async fn open_design_workspace(&self) -> std::result::Result<Json<DesignWorkspace>, String> {
        let runtime = self
            .workflow_backend()
            .await?
            .open_design_workspace()
            .await?;
        let snapshot = self.state.read().await;
        if runtime.project_id != snapshot.summary.project_id {
            return Err("workspace runtime belongs to another project".into());
        }
        let (root_anchor, process_candidates) = snapshot
            .design_targets()
            .map_err(|error| error.to_string())?;
        let workspace = DesignWorkspace {
            protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
            project: ProjectIdentity {
                protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
                project_id: snapshot.summary.project_id.clone(),
                project_name: snapshot.summary.project_name.clone(),
            },
            graph_revision: snapshot.summary.revision.clone(),
            source_manifest_revision: snapshot.summary.source_manifest_revision.clone(),
            root_anchor,
            process_candidates,
            launch_state: runtime.launch_state,
            active_diagram: runtime.active_diagram,
            selected_entity_refs: runtime.selected_entity_refs,
            interview: runtime.interview,
            proposal: runtime.proposal,
            diagnostic: runtime.diagnostic,
        };
        validate_design_workspace(&workspace)?;
        Ok(Json(workspace))
    }

    #[tool(
        description = "Start or resume a bounded durable design interview shared by Codex, Claude, and the browser."
    )]
    async fn save_design_interview(
        &self,
        Parameters(record): Parameters<InterviewRecord>,
    ) -> std::result::Result<Json<InterviewRecord>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .save_interview(record)
                .await?,
        ))
    }

    #[tool(
        description = "Submit a nonempty, typed, revision-bound proposal to the browser review inbox. Use exact case-sensitive element IDs from the saved diagram, including CMMN plan item IDs. Use lowerCamelCase for task and event member names after #. Correct validation errors and resubmit before reporting that a proposal is ready. Submission does not apply edits."
    )]
    async fn submit_diagram_proposal(
        &self,
        Parameters(record): Parameters<ProposalRecord>,
    ) -> std::result::Result<Json<ProposalRecord>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .submit_proposal(record)
                .await?,
        ))
    }

    #[tool(description = "Get current durable proposal state and any publication receipt.")]
    async fn get_diagram_proposal(
        &self,
        Parameters(request): Parameters<ProposalLookupRequest>,
    ) -> std::result::Result<Json<ProposalRecord>, String> {
        self.workflow_backend()
            .await?
            .get_proposal(request.proposal_id)
            .await?
            .map(Json)
            .ok_or_else(|| "proposal not found".into())
    }

    #[tool(
        description = "Wait a bounded time for a proposal state revision to change. Returns the current resumable state on timeout."
    )]
    async fn wait_for_diagram_proposal(
        &self,
        Parameters(request): Parameters<ProposalWaitRequest>,
    ) -> std::result::Result<Json<ProposalRecord>, String> {
        if request.timeout_ms > 30_000 {
            return Err("proposal wait timeout exceeds 30000 ms".into());
        }
        let backend = self.workflow_backend().await?;
        let deadline =
            tokio::time::Instant::now() + std::time::Duration::from_millis(request.timeout_ms);
        loop {
            let record = backend
                .get_proposal(request.proposal_id.clone())
                .await?
                .ok_or_else(|| "proposal not found".to_string())?;
            if record.state_revision > request.after_state_revision
                || tokio::time::Instant::now() >= deadline
            {
                return Ok(Json(record));
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }

    #[tool(
        description = "Cancel an awaiting-review proposal using compare-and-swap state revision."
    )]
    async fn cancel_diagram_proposal(
        &self,
        Parameters(request): Parameters<ProposalWaitRequest>,
    ) -> std::result::Result<Json<ProposalRecord>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .cancel_proposal(request.proposal_id, request.after_state_revision)
                .await?,
        ))
    }

    #[tool(
        description = "Get the current Play-to-build request, if the developer has clicked Play."
    )]
    async fn get_build_request(&self) -> std::result::Result<Json<Option<BuildRequest>>, String> {
        Ok(Json(self.workflow_backend().await?.get_build().await?))
    }

    #[tool(
        description = "Wait briefly for the developer to click Play or for the current build state to advance."
    )]
    async fn wait_for_build_request(
        &self,
        Parameters(request): Parameters<BuildWaitRequest>,
    ) -> std::result::Result<Json<Option<BuildRequest>>, String> {
        if request.timeout_ms > 30_000 {
            return Err("build wait timeout exceeds 30000 ms".into());
        }
        let backend = self.workflow_backend().await?;
        let deadline =
            tokio::time::Instant::now() + std::time::Duration::from_millis(request.timeout_ms);
        loop {
            let current = backend.get_build().await?;
            if current
                .as_ref()
                .is_some_and(|value| value.request_revision > request.after_request_revision)
                || tokio::time::Instant::now() >= deadline
            {
                return Ok(Json(current));
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }

    #[allow(dead_code)]
    async fn start_build(
        &self,
        Parameters(request): Parameters<BuildStartRequest>,
    ) -> std::result::Result<Json<BuildRequest>, String> {
        let update = BuildUpdate {
            request_id: request.request_id,
            expected_request_revision: request.expected_request_revision,
            state: BuildState::Building,
            changed_paths: vec![],
            checks: BTreeMap::new(),
            diagnostic: None,
        };
        Ok(Json(
            self.workflow_backend().await?.update_build(update).await?,
        ))
    }

    #[allow(dead_code)]
    async fn complete_build(
        &self,
        Parameters(update): Parameters<BuildUpdate>,
    ) -> std::result::Result<Json<BuildRequest>, String> {
        if !matches!(update.state, BuildState::Complete | BuildState::Failed) {
            return Err("complete_build state must be complete or failed".into());
        }
        if update.changed_paths.len() > 100 || update.checks.len() > 50 {
            return Err("build evidence exceeds configured bounds".into());
        }
        Ok(Json(
            self.workflow_backend().await?.update_build(update).await?,
        ))
    }

    #[allow(dead_code)]
    async fn create_build_plan(
        &self,
        Parameters(request): Parameters<CreateBuildPlanFromIntentRequest>,
    ) -> std::result::Result<Json<PlanIntentOutcome>, String> {
        if request.description.len() > 4_096 {
            return Err("plan description exceeds 4096 characters".into());
        }
        let candidates = self
            .resolve_plan_intent(&request.description, 8)
            .await
            .map_err(|error| error.to_string())?;
        let selected = if let Some(scope_ref) = request.selected_scope_ref.as_deref() {
            candidates
                .iter()
                .find(|candidate| candidate.entity.id == scope_ref)
        } else {
            match candidates.as_slice() {
                [candidate] if candidate.score >= 100 => Some(candidate),
                [first, second, ..] if first.score >= 100 && first.score > second.score + 100 => {
                    Some(first)
                }
                _ => None,
            }
        };
        let Some(selected) = selected else {
            return Ok(Json(PlanIntentOutcome {
                diagnostic: Some(if candidates.is_empty() {
                    "No reachable diagram item matched that description.".into()
                } else {
                    "Choose one of these numbered diagram items and call create_build_plan again with selectedScopeRef.".into()
                }),
                candidates,
                plan: None,
            }));
        };
        let create = CreateBuildPlanRequest {
            chat: request.chat,
            protocol_version: request.protocol_version,
            project_id: request.project_id,
            diagram_path: selected.citation.diagram.clone(),
            selected_entity_ref: selected.entity.source_id.clone(),
            expected_source_manifest_revision: request.expected_source_manifest_revision,
            expected_graph_revision: request.expected_graph_revision,
            semantic_bump: request.semantic_bump,
            expected_prior_version: request.expected_prior_version,
        };
        let plan = self
            .workflow_backend()
            .await?
            .create_build_plan(create, Some(selected.entity.id.clone()))
            .await?;
        Ok(Json(PlanIntentOutcome {
            candidates: vec![],
            plan: Some(plan),
            diagnostic: None,
        }))
    }

    #[tool(
        description = "List saved plans grouped by stable chat identity. isCurrent identifies the active plan within each chat. Viewing a chat never changes execution."
    )]
    async fn list_build_plans(&self) -> std::result::Result<Json<Vec<BuildPlanSummary>>, String> {
        Ok(Json(
            self.workflow_backend().await?.list_build_plans().await,
        ))
    }

    #[tool(
        description = "Retrieve one build plan by opaque plan ID or exact scope-URN@semantic-version selector."
    )]
    async fn get_build_plan(
        &self,
        Parameters(request): Parameters<BuildPlanLookup>,
    ) -> std::result::Result<Json<BuildPlanRecord>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .get_build_plan(request.selector)
                .await?,
        ))
    }

    #[tool(
        description = "Wait a bounded time for an exact build plan progress revision to advance."
    )]
    async fn wait_for_build_plan(
        &self,
        Parameters(request): Parameters<BuildPlanWait>,
    ) -> std::result::Result<Json<BuildPlanRecord>, String> {
        if request.timeout_ms > 30_000 {
            return Err("build-plan wait timeout exceeds 30000 ms".into());
        }
        let backend = self.workflow_backend().await?;
        let deadline =
            tokio::time::Instant::now() + std::time::Duration::from_millis(request.timeout_ms);
        loop {
            let current = backend.get_build_plan(request.selector.clone()).await?;
            if current.progress.progress_revision > request.after_progress_revision
                || tokio::time::Instant::now() >= deadline
            {
                return Ok(Json(current));
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }

    #[allow(dead_code)]
    async fn claim_next_build_item(
        &self,
        Parameters(request): Parameters<BuildPlanClaimRequest>,
    ) -> std::result::Result<Json<BuildPlanRecord>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .claim_next_build_item(request)
                .await?,
        ))
    }

    #[allow(dead_code)]
    async fn control_build_plan(
        &self,
        Parameters(request): Parameters<crate::delivery_protocol::BuildControlRequest>,
    ) -> std::result::Result<Json<BuildPlanRecord>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .control_build_plan(request)
                .await?,
        ))
    }

    #[tool(
        description = "Read up to 50 correlated execution events after a plan revision. Events exclude full tool output and reasoning transcripts."
    )]
    async fn get_build_plan_events(
        &self,
        Parameters(request): Parameters<crate::delivery_protocol::BuildEventsRequest>,
    ) -> std::result::Result<Json<crate::delivery_protocol::BuildEventsPage>, String> {
        let record = self
            .workflow_backend()
            .await?
            .get_build_plan(request.plan_id)
            .await?;
        Ok(Json(record.event_page(request.after)))
    }

    #[allow(dead_code)]
    async fn update_build_permission(
        &self,
        Parameters(update): Parameters<crate::delivery_protocol::BuildPermissionUpdate>,
    ) -> std::result::Result<Json<BuildPlanRecord>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .update_build_permission(update)
                .await?,
        ))
    }

    #[tool(
        description = "Load claim-bound context for the active node's anchored task group, local graph connections, scoped semantic matches, and dependency evidence. Developer modification status is permission only; execution progress is tracked separately per plan and node."
    )]
    async fn get_build_item_context(
        &self,
        Parameters(request): Parameters<BuildPlanLookup>,
    ) -> std::result::Result<Json<BuildWorkItemContext>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .build_item_context(request.selector)
                .await?,
        ))
    }

    #[allow(dead_code)]
    async fn record_build_item_result(
        &self,
        Parameters(request): Parameters<BuildItemResultRequest>,
    ) -> std::result::Result<Json<BuildPlanRecord>, String> {
        if request.completion.evidence.changed_paths.len() > 512
            || request.completion.evidence.checks.len() > 100
            || request.completion.evidence.physical_effects.len() > 256
        {
            return Err("build work-item evidence exceeds configured bounds".into());
        }
        Ok(Json(
            self.workflow_backend()
                .await?
                .record_build_item(request.completion, request.success)
                .await?,
        ))
    }

    #[allow(dead_code)]
    async fn complete_build_plan(
        &self,
        Parameters(request): Parameters<CompleteBuildPlanRequest>,
    ) -> std::result::Result<Json<BuildPlanRecord>, String> {
        if request.checks.len() > 100 {
            return Err("build-plan checks exceed configured bounds".into());
        }
        Ok(Json(
            self.workflow_backend()
                .await?
                .complete_build_plan(request)
                .await?,
        ))
    }

    #[allow(dead_code)]
    async fn publish_generated_contract(
        &self,
        Parameters(submission): Parameters<GeneratedContractSubmission>,
    ) -> std::result::Result<Json<DocumentRevision>, String> {
        Ok(Json(
            self.workflow_backend()
                .await?
                .publish_generated_contract(submission)
                .await?,
        ))
    }

    #[tool(
        description = "Submit a confined, revision-validated set of durable diagram or Markdown documents for graph synchronization. The server reads all content itself."
    )]
    async fn synchronize_documents(
        &self,
        Parameters(request): Parameters<SynchronizationRequest>,
    ) -> std::result::Result<Json<GraphRefreshOutcome>, String> {
        crate::delivery_protocol::require_current_version(&request.protocol_version)?;
        let expected_project = project_id(&self.project).map_err(|error| error.to_string())?;
        if request.project_id != expected_project {
            return Err("synchronization request belongs to another project".into());
        }
        let snapshot = self.state.read().await;
        if let Some(base) = &request.base_manifest_revision
            && base != &snapshot.source_manifest.revision
        {
            return Err(format!(
                "source manifest is stale: expected {}, current {}",
                base, snapshot.source_manifest.revision
            ));
        }
        let mut validated = Vec::new();
        for document in request.documents {
            let path = validate_changed_path(&self.project, &document.path)
                .map_err(|error| error.to_string())?;
            let durable = durable_document_revision(&self.project, &path)
                .map_err(|error| error.to_string())?;
            if durable != document.revision {
                return Err(format!(
                    "durable revision is stale for {path}: submitted {}, current {durable}",
                    document.revision
                ));
            }
            let kind = match document.change_kind.as_str() {
                "created" => DocumentChangeKind::Created,
                "replaced" => DocumentChangeKind::Replaced,
                "renamed" => DocumentChangeKind::Renamed,
                "deleted" => DocumentChangeKind::Deleted,
                other => return Err(format!("unsupported change kind: {other}")),
            };
            validated.push((path, kind));
        }
        drop(snapshot);
        if validated.is_empty() {
            return Ok(Json(self.refresh_status().await));
        }
        let notification_id = NEXT_NOTIFICATION_ID.fetch_add(1, Ordering::Relaxed);
        let mut outcome = None;
        for (path, kind) in validated {
            outcome = Some(self.enqueue_refresh(notification_id, path, kind).await);
        }
        Ok(Json(outcome.expect("validated change set is non-empty")))
    }

    #[tool(
        description = "Return deterministic, revision-bound implementation context for unlocked candidates. Open context is read-only until the claimed build permission workflow records explicit approval."
    )]
    async fn get_implementation_context(
        &self,
        Parameters(request): Parameters<ImplementationContextRequest>,
    ) -> std::result::Result<Json<ImplementationContext>, String> {
        crate::delivery_protocol::require_current_version(&request.protocol_version)?;
        let snapshot = self.state.read().await;
        if request.project_id != snapshot.summary.project_id {
            return Err("implementation context request belongs to another project".into());
        }
        if request.graph_revision != snapshot.summary.revision {
            return Err(format!(
                "revalidation required: requested graph revision {}, active {}",
                request.graph_revision, snapshot.summary.revision
            ));
        }
        if request.entity_refs.is_empty() || request.entity_refs.len() > 100 {
            return Err(
                "implementation context requires between 1 and 100 entity references".into(),
            );
        }
        let mut entities = Vec::new();
        let mut citations = BTreeMap::new();
        for id in &request.entity_refs {
            let entity = snapshot
                .entities
                .get(id)
                .ok_or_else(|| format!("unknown implementation entity: {id}"))?;
            if !entity.development_scope_eligible {
                return Err(format!(
                    "entity is not eligible for implementation context (locked or unsupported): {id}"
                ));
            }
            entities.push(entity.clone());
            if let Some(citation) = snapshot.source_map.get(id) {
                citations.insert(id.clone(), citation.clone());
            }
        }
        let selected = request
            .entity_refs
            .iter()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        let relationships = snapshot
            .relations
            .iter()
            .filter(|relation| {
                selected.contains(&relation.source) || selected.contains(&relation.target)
            })
            .cloned()
            .collect::<Vec<_>>();
        let excluded_entity_refs = snapshot
            .entities
            .values()
            .filter(|entity| !entity.development_scope_eligible)
            .map(|entity| entity.id.clone())
            .collect::<Vec<_>>();
        let encoded = serde_json::to_vec(&(&entities, &relationships, &citations)).unwrap();
        let contract_revision = format!("sha256:{:x}", Sha256::digest(encoded));
        let permission_required_refs = entities
            .iter()
            .filter(|entity| {
                !entity.implementation_status.is_some_and(|status| {
                    status.modification_policy()
                        == crate::delivery_protocol::ModificationPolicy::Automatic
                })
            })
            .map(|entity| entity.id.clone())
            .collect::<Vec<_>>();
        Ok(Json(ImplementationContext {
            permission_required_refs: permission_required_refs.clone(),
            grant: crate::delivery_protocol::ImplementationContextGrant {
                protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
                project_id: snapshot.summary.project_id.clone(),
                graph_revision: snapshot.summary.revision.clone(),
                source_manifest_revision: snapshot.summary.source_manifest_revision.clone(),
                entity_refs: request
                    .entity_refs
                    .into_iter()
                    .filter(|id| !permission_required_refs.contains(id))
                    .collect(),
            },
            entities,
            relationships,
            citations,
            excluded_entity_refs,
            contract_revision,
        }))
    }

    #[tool(
        description = "Return and verify the project identity, root schematic, snapshot revision, model, counts, and diagnostics. Call this before other Software Schematic tools."
    )]
    async fn get_project_model(&self) -> Json<SnapshotSummary> {
        Json(self.summary().await)
    }

    #[tool(
        description = "Get one compiled schematic diagram, node, or edge by universal URN, semantic owner plus source ID, canonical Name, or unambiguous source ID."
    )]
    async fn get_entity(
        &self,
        Parameters(p): Parameters<EntityRequest>,
    ) -> std::result::Result<Json<EntityResult>, String> {
        self.state
            .read()
            .await
            .get_entity(
                p.id.as_deref(),
                p.owner_name.as_deref(),
                p.source_id.as_deref(),
                p.name.as_deref(),
            )
            .map(Json)
            .map_err(|e| e.to_string())
    }

    #[tool(
        description = "Resolve natural proposal language to an unlocked root and conditional development scope. Open candidates require explicit permission before modification. Returns candidates instead of guessing when ambiguous."
    )]
    async fn resolve_development_scope(
        &self,
        Parameters(p): Parameters<ScopeRequest>,
    ) -> std::result::Result<Json<ScopeResult>, String> {
        self.state
            .read()
            .await
            .resolve_scope(&p.proposal, p.root_id.as_deref(), p.limit)
            .map(Json)
            .map_err(|e| e.to_string())
    }

    #[tool(
        description = "Traverse a bounded compiled schematic neighborhood from a universal entity URN. CONTAINS is downward ownership; REFERENCES links exploded processes. COMPOSES_TO remains accepted as a REFERENCES filter alias."
    )]
    async fn get_neighbors(
        &self,
        Parameters(p): Parameters<NeighborRequest>,
    ) -> std::result::Result<Json<Vec<EntityResult>>, String> {
        self.state
            .read()
            .await
            .neighbors(
                &p.id,
                p.hops,
                &p.relation_types,
                &p.direction,
                &p.entity_kinds,
                p.limit,
            )
            .map(Json)
            .map_err(|e| e.to_string())
    }

    #[tool(
        description = "Search compiled schematic metadata and Markdown using Grafeo native text/vector hybrid retrieval."
    )]
    async fn search_model(
        &self,
        Parameters(p): Parameters<SearchRequest>,
    ) -> std::result::Result<Json<Vec<SearchResult>>, String> {
        self.state
            .read()
            .await
            .search(
                &p.query,
                p.owner_name.as_deref(),
                &p.entity_kinds,
                p.neighborhood_root.as_deref(),
                p.max_distance,
                p.limit,
            )
            .map(Json)
            .map_err(|e| e.to_string())
    }
}

#[tool_handler(router=self.tool_router)]
impl ServerHandler for SchematicMcp {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build()).with_instructions("Project-local live Software Schematic service. Verify project identity and read get_live_sessions. Use control_live_session for one current task set per chat, concurrent native workers, truthful activity, focused results, and controller questions. Use edit_live_design to preview changes in design language and apply developer-authorized changes in chat without a web action. Open/green means evaluate; in-progress/orange means actual task execution; closed/white means skip until updated. Implement exactly the node Markdown and linked design with minimal code/documentation; do not invent persistence, failure flows, or hardening. When a question is required the controller asks in chat and the worker takes another ready task. No Play, browser approval, version selection, or custom remote execution API is required. Historical plans are read-only. Graph queries remain read-only and typed design updates accept no raw XML.")
    }
}

fn project_id(project: &Path) -> SswResult<String> {
    let value = fs::read_to_string(project.join(".ss/project-id"))?;
    let value = value.trim();
    if value.is_empty() {
        return Err(Error::Message(".ss/project-id is empty".into()));
    }
    Ok(value.into())
}

fn validate_changed_path(project: &Path, path: &str) -> SswResult<String> {
    let candidate = Path::new(path);
    if candidate.as_os_str().is_empty()
        || candidate.is_absolute()
        || candidate
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        || !matches!(
            candidate.extension().and_then(|value| value.to_str()),
            Some("bpmn" | "cmmn" | "md")
        )
    {
        return Err(Error::Message(
            "changed document path is not a confined BPMN, CMMN, or Markdown path".into(),
        ));
    }
    let schematics = project.join("schematics").canonicalize()?;
    let target = schematics.join(candidate);
    let confined = if target.exists() {
        target.canonicalize()?.starts_with(&schematics)
    } else {
        target
            .parent()
            .and_then(|parent| parent.canonicalize().ok())
            .is_some_and(|parent| parent.starts_with(&schematics))
    };
    if !confined {
        return Err(Error::Message(
            "changed document path escapes schematics".into(),
        ));
    }
    Ok(candidate.to_string_lossy().replace('\\', "/"))
}

fn durable_document_revision(project: &Path, path: &str) -> SswResult<String> {
    let bytes = fs::read(project.join("schematics").join(path))?;
    let authored = if path.ends_with(".md") {
        let text = String::from_utf8(bytes)
            .map_err(|_| Error::Message(format!("{path}: Markdown must be UTF-8")))?;
        crate::embedding_document::parse_markdown(&text)
            .body
            .into_bytes()
    } else {
        bytes
    };
    Ok(format!("sha256:{:x}", Sha256::digest(&authored)))
}

static NEXT_NOTIFICATION_ID: AtomicU64 = AtomicU64::new(1);

pub async fn serve_mcp(project: PathBuf) -> SswResult<()> {
    crate::project_runtime::serve_mcp_proxy(project).await
}

pub async fn serve_mcp_stream(
    server: SchematicMcp,
    stream: tokio::net::TcpStream,
) -> SswResult<()> {
    let service = server
        .serve(stream)
        .await
        .map_err(|e| Error::Message(format!("MCP initialization: {e}")))?;
    service
        .waiting()
        .await
        .map(|_| ())
        .map_err(|e| Error::Message(format!("MCP service: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        delivery_protocol::{BrowserSession, DAEMON_PROTOCOL_VERSION, ProposalState},
        project_runtime::{BrowserLauncher, ProjectRuntime},
    };
    use std::fs;
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn live_session_response_keeps_tasks_and_history_without_idle_native_worker_payload() {
        use crate::live_sessions::{Command, Store, Worker};
        let dir = tempdir().unwrap();
        let mut store = Store::open(dir.path(), "transport-test").unwrap();
        let opened = store
            .command(Command::Open {
                chat_id: "chat".into(),
                name: "Build".into(),
                goal: "Keep original fixture".into(),
            })
            .unwrap();
        let session = opened["sessionId"].as_str().unwrap().to_string();
        store
            .command(Command::AddGoal {
                session_id: session.clone(),
                goal: "Run full storage E2E".into(),
            })
            .unwrap();
        let task = store
            .command(Command::AddGoalTask {
                session_id: session.clone(),
                scope_of_change: "run".into(),
                description: "Run documented test".into(),
                system_refs: vec![],
                depends_on: vec![],
            })
            .unwrap();
        store
            .command(Command::RegisterWorker {
                worker_id: "ssw-native-current".into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        store
            .command(Command::Claim {
                session_id: session,
                worker_id: "ssw-native-current".into(),
                task_id: Some(task["taskId"].as_str().unwrap().into()),
                scope_ref: None,
            })
            .unwrap();
        for id in (0..1000)
            .map(|i| format!("ssw-native-idle-{i}"))
            .chain(["connected-idle".to_string()])
        {
            store.state.workers.insert(
                id.clone(),
                Worker {
                    reasoning_effort: "low".into(),
                    id,
                    provider: "codex".into(),
                    capacity: 1,
                    remote: false,
                    last_contact: 0,
                },
            );
        }
        let original = serde_json::to_value(&store.state).unwrap();
        let view = compact_live_session_response(store.state.clone());
        assert_eq!(view.workers.len(), 2);
        assert!(view.workers.contains_key("ssw-native-current"));
        assert!(view.workers.contains_key("connected-idle"));
        assert_eq!(
            serde_json::to_value(&view.sessions).unwrap(),
            original["sessions"]
        );
        assert_eq!(
            serde_json::to_value(&store.state).unwrap(),
            original,
            "read filtering must never mutate durable history"
        );
        assert!(
            serde_json::to_vec(&view).unwrap().len()
                < serde_json::to_vec(&store.state).unwrap().len() / 2
        );
    }

    #[derive(Default)]
    struct UnexpectedLauncher;

    impl BrowserLauncher for UnexpectedLauncher {
        fn open(&self, _target: &str) -> std::result::Result<(), String> {
            Err("browser should not open when a session is connected".into())
        }
    }

    #[derive(Default)]
    struct RecordingLauncher(std::sync::atomic::AtomicUsize);

    impl BrowserLauncher for RecordingLauncher {
        fn open(&self, _target: &str) -> std::result::Result<(), String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }
    #[test]
    fn defaults_are_bounded() {
        assert_eq!(default_hops(), 1);
        assert_eq!(default_limit(), 20);
    }

    fn fixture() -> tempfile::TempDir {
        let directory = tempdir().unwrap();
        fs::create_dir_all(directory.path().join(".ss")).unwrap();
        fs::create_dir_all(directory.path().join("schematics/docs")).unwrap();
        fs::write(directory.path().join(".ss/project-id"), "mcp-fixture\n").unwrap();
        fs::write(directory.path().join("schematics/main.cmmn"), r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:task id="Checkout" name="Checkout" ssw:implementationStatus="modify"/><cmmn:task id="Payment" name="Payment" ssw:implementationStatus="new"/><cmmn:task id="Locked" name="Archive" ssw:implementationStatus="locked"/><cmmn:processTask id="OrderDef" name="Order" ssw:architecturalName="shop.Order"/><cmmn:planItem id="Order" definitionRef="OrderDef"/></cmmn:definitions>"#).unwrap();
        fs::write(
            directory.path().join("schematics/docs/Checkout.md"),
            "# Checkout\nValidate and submit customer orders.",
        )
        .unwrap();
        fs::write(
            directory.path().join("schematics/docs/Payment.md"),
            "# Payment\nCollect customer payment.",
        )
        .unwrap();
        directory
    }

    #[tokio::test]
    async fn name_publication_rechecks_latest_durable_owner() {
        let project = crate::schematic_graph::hierarchical_fixture();
        let server = SchematicMcp::load(project.path(), LoadOptions::deterministic_test()).unwrap();
        let source_lock = Arc::new(Mutex::new(()));
        server.attach_document_write_lock(source_lock.clone());
        let guard = source_lock.lock().await;
        server.schedule_name_embeddings();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if !server.name_embedding_jobs.lock().await.is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let source = project.path().join("schematics/main.cmmn");
        let xml = fs::read_to_string(&source)
            .unwrap()
            .replace("cybling.other", "cybling.missing");
        fs::write(source, xml).unwrap();
        drop(guard);
        server
            .notify_document_changed("main.cmmn", DocumentChangeKind::Replaced)
            .await;
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let snapshot = server.state.read().await.clone();
                if snapshot.summary.name_vector_readiness
                    == crate::schematic_graph::VectorReadiness::Current
                    && snapshot
                        .entities
                        .values()
                        .any(|e| e.name.as_deref() == Some("cybling.missing"))
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        for entry in fs::read_dir(project.path().join(".ss/embeddings/names")).unwrap() {
            let artifact: serde_json::Value =
                serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap();
            let owner = artifact["embedding"]["owner"].as_str().unwrap();
            if owner.ends_with("cybling#Other") {
                assert_eq!(
                    artifact["embedding"]["bodyHash"],
                    crate::embedding_document::body_hash(
                        "cybling.missing\nPackage/process: cybling"
                    )
                );
            }
        }
    }

    #[tokio::test]
    async fn runtime_backfills_name_vectors_and_surfaces_failure() {
        let project = crate::schematic_graph::hierarchical_fixture();
        let server = SchematicMcp::load(project.path(), LoadOptions::deterministic_test()).unwrap();
        let source = server.summary().await.revision;
        server.schedule_name_embeddings();
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if server.summary().await.name_vector_readiness
                    == crate::schematic_graph::VectorReadiness::Current
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(server.summary().await.revision, source);
        assert_eq!(
            server.get_project_model().await.0.name_vector_readiness,
            crate::schematic_graph::VectorReadiness::Current
        );
        let failed_project = crate::schematic_graph::hierarchical_fixture();
        let mut options = LoadOptions::deterministic_test();
        options.embedding = crate::schematic_graph::EmbeddingProfile::FailingTest;
        let failed = SchematicMcp::load(failed_project.path(), options).unwrap();
        failed.schedule_name_embeddings();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if failed.get_project_model().await.0.name_vector_readiness
                    == crate::schematic_graph::VectorReadiness::Degraded
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(failed.get_project_model().await.0.diagnostics.iter().any(
            |d| d.code == crate::schematic_graph::DiagnosticCode::NameEmbeddingDerivationFailed
        ));
    }

    #[tokio::test]
    async fn publication_verification_waits_for_refresh_beyond_thirty_seconds() {
        let directory = fixture();
        let mut options = LoadOptions::deterministic_test();
        // Production SDKDomainAccess publication took 38s; the old 30s
        // verifier incorrectly reported a revision mismatch during processing.
        options.refresh_delay = std::time::Duration::from_secs(31);
        let server = SchematicMcp::load(directory.path(), options).unwrap();
        let path = directory.path().join("schematics/docs/Checkout.md");
        fs::write(&path, "Updated design awaiting slow publication.\n").unwrap();
        let documents = vec![DocumentRevision {
            path: "docs/Checkout.md".into(),
            revision: crate::content_revision(&fs::read(path).unwrap()),
        }];
        server
            .notify_document_changed("docs/Checkout.md", DocumentChangeKind::Replaced)
            .await;
        server.verify_live_documents(&documents).await.unwrap();
    }

    #[tokio::test]
    async fn publication_verification_requires_exact_live_revisions() {
        let directory = fixture();
        let server =
            SchematicMcp::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let documents = server
            .state
            .read()
            .await
            .source_manifest
            .documents
            .iter()
            .map(
                |(path, revision)| crate::delivery_protocol::DocumentRevision {
                    path: path.clone(),
                    revision: revision.clone(),
                },
            )
            .collect::<Vec<_>>();
        assert!(!documents.is_empty());
        server.verify_live_documents(&documents).await.unwrap();
        *server.refresh.status.write().await =
            GraphRefreshOutcome::not_running("publication unavailable");
        let mut unpublished = documents;
        unpublished[0].revision = "sha256:unpublished".into();
        let diagnostic = server
            .verify_live_documents(&unpublished)
            .await
            .unwrap_err()
            .to_string();
        assert!(diagnostic.contains("saved"));
        assert!(diagnostic.contains("Do not report completion"));
        let (nodes, _) = server.live_inventory().await;
        let node = nodes.first().unwrap();
        let definition = server
            .get_live_node_definition(Parameters(LiveNodeDefinitionRequest {
                node_ref: node.id.clone(),
            }))
            .await
            .unwrap()
            .0;
        assert_eq!(definition["node"]["label"], node.label);
        assert!(definition["expectedRevisions"].is_object());
    }

    #[tokio::test]
    async fn publication_recovery_is_read_only_and_rejects_disk_or_graph_mismatch() {
        let directory = fixture();
        let server =
            SchematicMcp::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let path = "docs/Checkout.md";
        let file = directory.path().join("schematics").join(path);
        let before = fs::read(&file).unwrap();
        let original = DocumentRevision {
            path: path.into(),
            revision: durable_document_revision(directory.path(), path).unwrap(),
        };
        let status = serde_json::to_value(server.refresh_status_public().await).unwrap();
        let verified = server
            .verify_live_publication(Parameters(PublicationVerificationRequest {
                documents: vec![original.clone()],
            }))
            .await
            .unwrap()
            .0;
        assert_eq!(verified["liveModelVerified"], true);
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(
            serde_json::to_value(server.refresh_status_public().await).unwrap(),
            status
        );
        assert!(
            server
                .verify_live_publication(Parameters(PublicationVerificationRequest {
                    documents: vec![]
                }))
                .await
                .err()
                .unwrap()
                .contains("at least one")
        );
        // A previously published revision cannot verify a later independent save.
        fs::write(&file, "A different saved design.").unwrap();
        assert!(
            server
                .verify_live_publication(Parameters(PublicationVerificationRequest {
                    documents: vec![original]
                }))
                .await
                .err()
                .unwrap()
                .contains("saved revision does not match")
        );
        // Matching the disk alone cannot verify an unpublished document either.
        *server.refresh.status.write().await =
            GraphRefreshOutcome::not_running("publication unavailable");
        let saved = DocumentRevision {
            path: path.into(),
            revision: durable_document_revision(directory.path(), path).unwrap(),
        };
        assert!(
            server
                .verify_live_publication(Parameters(PublicationVerificationRequest {
                    documents: vec![saved]
                }))
                .await
                .err()
                .unwrap()
                .contains("publication unavailable")
        );
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            "A different saved design."
        );
    }

    #[tokio::test]
    async fn advertises_query_only_tools_and_resolves_scope() {
        let directory = fixture();
        let server =
            SchematicMcp::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let names: Vec<_> = server
            .tool_router
            .list_all()
            .into_iter()
            .map(|tool| tool.name.to_string())
            .collect();
        for expected in [
            "get_project_model",
            "get_live_node_definition",
            "get_live_sessions",
            "control_live_session",
            "edit_live_design",
            "verify_live_publication",
            "render_live_flow",
            "get_entity",
            "resolve_development_scope",
            "get_neighbors",
            "search_model",
            "get_delivery_capabilities",
            "synchronize_documents",
            "get_implementation_context",
            "open_design_workspace",
            "list_build_plans",
            "get_build_plan",
            "wait_for_build_plan",
            "get_build_item_context",
        ] {
            assert!(names.contains(&expected.into()));
        }
        assert!(!names.contains(&"reload_model".into()));
        let summary = server.get_project_model().await.0;
        assert_eq!(summary.project_id, "mcp-fixture");
        let scope = server
            .resolve_development_scope(Parameters(ScopeRequest {
                proposal: "Checkout".into(),
                root_id: None,
                limit: 20,
            }))
            .await
            .unwrap()
            .0;
        assert!(
            scope
                .candidates
                .iter()
                .all(|candidate| candidate.root.development_scope_eligible)
        );

        let capabilities = server.get_delivery_capabilities().await.0;
        assert_eq!(
            capabilities.delivery_protocol_version,
            DELIVERY_PROTOCOL_VERSION
        );
        assert!(
            capabilities
                .features
                .contains(&"guidedDesignWorkspace".into())
        );
        assert!(
            capabilities
                .features
                .contains(&"automaticBpmnLayout".into())
        );
        assert!(
            capabilities
                .features
                .contains(&"bpmnCollaborationLayout".into())
        );
        let open_tool = server
            .tool_router
            .list_all()
            .into_iter()
            .find(|tool| tool.name == "open_design_workspace")
            .unwrap();
        let open_schema = serde_json::to_string(&open_tool.input_schema).unwrap();
        for forbidden in ["token", "url", "path", "xml", "approve"] {
            assert!(!open_schema.to_ascii_lowercase().contains(forbidden));
        }
        for tool_name in [
            "create_build_plan",
            "claim_next_build_item",
            "record_build_item_result",
            "publish_generated_contract",
        ] {
            assert!(!names.contains(&tool_name.into()));
        }
        for tool_name in [
            "control_live_session",
            "edit_live_design",
            "render_live_flow",
        ] {
            let tool = server
                .tool_router
                .list_all()
                .into_iter()
                .find(|t| t.name == tool_name)
                .unwrap();
            assert_eq!(
                tool.input_schema.get("type").and_then(|v| v.as_str()),
                Some("object")
            );
        }
        let selected = scope.selected_root.clone().unwrap();
        let context = server
            .get_implementation_context(Parameters(ImplementationContextRequest {
                protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
                project_id: "mcp-fixture".into(),
                graph_revision: server.summary().await.revision,
                entity_refs: vec![selected.id.clone()],
            }))
            .await
            .unwrap()
            .0;
        assert_eq!(context.grant.entity_refs, vec![selected.id]);
        assert!(context.contract_revision.starts_with("sha256:"));
        assert!(
            scope
                .candidates
                .iter()
                .any(|candidate| candidate.root.source_id.as_deref() == Some("Checkout"))
        );
        assert_eq!(
            scope
                .selected_root
                .as_ref()
                .and_then(|root| root.source_id.as_deref()),
            Some("Checkout")
        );
        let ambiguous = server
            .resolve_development_scope(Parameters(ScopeRequest {
                proposal: "customer".into(),
                root_id: None,
                limit: 1_000,
            }))
            .await
            .unwrap()
            .0;
        assert!(ambiguous.candidates.len() <= 50);
        assert!(ambiguous.selected_root.is_none());
        assert!(
            server
                .resolve_development_scope(Parameters(ScopeRequest {
                    proposal: "archive".into(),
                    root_id: Some("urn:ssw:mcp-fixture:shop#Locked".into()),
                    limit: 20
                }))
                .await
                .is_err()
        );
        let no_scope = fixture();
        let path = no_scope.path().join("schematics/main.cmmn");
        let xml = fs::read_to_string(&path)
            .unwrap()
            .replace("modify", "open")
            .replace("new", "open");
        fs::write(path, xml).unwrap();
        let server =
            SchematicMcp::load(no_scope.path(), LoadOptions::deterministic_test()).unwrap();
        let result = server
            .resolve_development_scope(Parameters(ScopeRequest {
                proposal: "checkout".into(),
                root_id: None,
                limit: 20,
            }))
            .await
            .unwrap()
            .0;
        let open = result.selected_root.unwrap();
        assert!(result.authorized.iter().any(|entity| entity.id == open.id));
        assert!(result.permission_required.is_empty());
        let context = server
            .get_implementation_context(Parameters(ImplementationContextRequest {
                protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
                project_id: "mcp-fixture".into(),
                graph_revision: server.summary().await.revision,
                entity_refs: vec![open.id.clone()],
            }))
            .await
            .unwrap()
            .0;
        assert_eq!(context.grant.entity_refs, vec![open.id]);
        assert!(context.permission_required_refs.is_empty());
    }

    #[tokio::test]
    async fn open_workspace_merges_current_project_model_and_resumable_state() {
        let directory = fixture();
        let runtime = ProjectRuntime::load_with_browser_launcher(
            directory.path(),
            LoadOptions::deterministic_test(),
            Arc::new(UnexpectedLauncher),
        )
        .unwrap();
        runtime
            .set_browser_base_url("http://127.0.0.1:4444".into())
            .unwrap();
        runtime
            .register_session(BrowserSession {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                session_id: "browser".into(),
                daemon_generation: runtime.generation.to_string(),
                active_diagram: Some("main.cmmn".into()),
                selected_entity_refs: vec!["urn:ssw:mcp-fixture:shop#Checkout".into()],
                documents: BTreeMap::new(),
                dirty_documents: vec![],
                last_event_id: 0,
                heartbeat_epoch_ms: now_epoch_ms(),
            })
            .await
            .unwrap();
        runtime
            .save_interview(InterviewRecord {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                interview_id: "design".into(),
                project_id: "mcp-fixture".into(),
                active_diagram: "main.cmmn".into(),
                source_revisions: BTreeMap::new(),
                decisions: BTreeMap::from([("goal".into(), "Order goods".into())]),
                unresolved: vec!["recovery".into()],
                updated_at_epoch_ms: now_epoch_ms(),
            })
            .await
            .unwrap();
        let revision = durable_document_revision(directory.path(), "main.cmmn").unwrap();
        runtime
            .submit_proposal(ProposalRecord {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                proposal_id: "proposal".into(),
                interview_id: "design".into(),
                project_id: "mcp-fixture".into(),
                origin: "codex".into(),
                operation_registry_version: crate::assistant::SCHEMA_VERSION.into(),
                source_revisions: BTreeMap::from([("main.cmmn".into(), revision)]),
                diagram_path: "main.cmmn".into(),
                summary: "Refine ordering".into(),
                assumptions: vec![],
                warnings: vec![],
                operations: vec![serde_json::json!({
                    "type": "replace_diagram_markdown", "diagramPath": "main.cmmn", "markdown": "# Ordering"
                })],
                state: ProposalState::AwaitingReview,
                state_revision: 1,
                receipt: None,
                diagnostic: None,
                updated_at_epoch_ms: now_epoch_ms(),
            })
            .await
            .unwrap();
        runtime
            .graph
            .attach_workflow(Arc::new(runtime.clone()))
            .await;

        let workspace = runtime.graph.open_design_workspace().await.unwrap().0;
        assert_eq!(workspace.project.project_id, "mcp-fixture");
        assert_eq!(workspace.active_diagram.as_deref(), Some("main.cmmn"));
        assert_eq!(workspace.selected_entity_refs.len(), 1);
        assert_eq!(workspace.interview.as_ref().unwrap().interview_id, "design");
        assert_eq!(workspace.proposal.as_ref().unwrap().proposal_id, "proposal");
        assert!(
            workspace
                .process_candidates
                .iter()
                .any(|candidate| candidate.name.as_deref() == Some("shop.Order"))
        );
        let encoded = serde_json::to_string(&workspace).unwrap();
        assert!(!encoded.contains(runtime.token.as_str()));
        assert!(!encoded.contains("daemonToken"));
    }

    #[tokio::test]
    async fn open_workspace_rejects_a_foreign_runtime_backend() {
        let first = fixture();
        let second = fixture();
        fs::write(second.path().join(".ss/project-id"), "other-project\n").unwrap();
        let server = SchematicMcp::load(first.path(), LoadOptions::deterministic_test()).unwrap();
        let foreign = ProjectRuntime::load_with_browser_launcher(
            second.path(),
            LoadOptions::deterministic_test(),
            Arc::new(UnexpectedLauncher),
        )
        .unwrap();
        foreign
            .set_browser_base_url("http://127.0.0.1:5555".into())
            .unwrap();
        foreign
            .register_session(BrowserSession {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                session_id: "foreign".into(),
                daemon_generation: foreign.generation.to_string(),
                active_diagram: Some("main.cmmn".into()),
                selected_entity_refs: vec![],
                documents: BTreeMap::new(),
                dirty_documents: vec![],
                last_event_id: 0,
                heartbeat_epoch_ms: now_epoch_ms(),
            })
            .await
            .unwrap();
        server.attach_workflow(Arc::new(foreign)).await;
        let error = match server.open_design_workspace().await {
            Ok(_) => panic!("foreign runtime should be rejected"),
            Err(error) => error,
        };
        assert!(error.contains("another project"));
    }

    #[tokio::test]
    async fn open_workspace_requests_the_headless_runtime_browser_once() {
        let directory = fixture();
        let launcher = Arc::new(RecordingLauncher::default());
        let runtime = ProjectRuntime::load_with_browser_launcher(
            directory.path(),
            LoadOptions::deterministic_test(),
            launcher.clone(),
        )
        .unwrap();
        runtime
            .set_browser_base_url("http://127.0.0.1:6666".into())
            .unwrap();
        runtime
            .graph
            .attach_workflow(Arc::new(runtime.clone()))
            .await;
        let registering = runtime.clone();
        let observed = launcher.clone();
        tokio::spawn(async move {
            while observed.0.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                tokio::task::yield_now().await;
            }
            registering
                .register_session(BrowserSession {
                    protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                    session_id: "opened".into(),
                    daemon_generation: registering.generation.to_string(),
                    active_diagram: Some("main.cmmn".into()),
                    selected_entity_refs: vec![],
                    documents: BTreeMap::new(),
                    dirty_documents: vec![],
                    last_event_id: 0,
                    heartbeat_epoch_ms: now_epoch_ms(),
                })
                .await
                .unwrap();
        });

        let workspace = runtime.graph.open_design_workspace().await.unwrap().0;
        assert_eq!(
            workspace.launch_state,
            crate::delivery_protocol::WorkspaceLaunchState::OpenedAndConnected
        );
        assert_eq!(launcher.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(workspace.project.project_id, "mcp-fixture");
    }

    #[tokio::test]
    async fn initialized_project_workspace_smoke_is_orienting_and_non_mutating() {
        let directory = tempdir().unwrap();
        crate::init_project(directory.path()).unwrap();
        let schematics = directory.path().join("schematics");
        fs::create_dir_all(schematics.join("shop/Order")).unwrap();
        fs::write(
            schematics.join("main.cmmn"),
            r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:processTask id="OrderDef" name="Order" ssw:architecturalName="shop.Order"/><cmmn:planItem id="Order" definitionRef="OrderDef"/><cmmn:processTask id="RefundDef" name="Refund" ssw:architecturalName="shop.Refund"/><cmmn:planItem id="Refund" definitionRef="RefundDef"/></cmmn:definitions>"#,
        )
        .unwrap();
        fs::write(
            schematics.join("shop/Order/main.bpmn"),
            r#"<bpmn:definitions xmlns:bpmn="x" xmlns:ssw="y" id="Order" ssw:processName="shop.Order"><bpmn:process id="Process_1"><bpmn:startEvent id="Start_1"/></bpmn:process></bpmn:definitions>"#,
        )
        .unwrap();
        let root_before = fs::read(schematics.join("main.cmmn")).unwrap();
        let process_before = fs::read(schematics.join("shop/Order/main.bpmn")).unwrap();

        let launcher = Arc::new(RecordingLauncher::default());
        let runtime = ProjectRuntime::load_with_browser_launcher(
            directory.path(),
            LoadOptions::deterministic_test(),
            launcher.clone(),
        )
        .unwrap();
        runtime
            .set_browser_base_url("http://127.0.0.1:7777".into())
            .unwrap();
        runtime
            .save_interview(InterviewRecord {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                interview_id: "persisted".into(),
                project_id: runtime.project_id.to_string(),
                active_diagram: "main.cmmn".into(),
                source_revisions: BTreeMap::new(),
                decisions: BTreeMap::from([("goal".into(), "Sell products".into())]),
                unresolved: vec!["refund recovery".into()],
                updated_at_epoch_ms: now_epoch_ms(),
            })
            .await
            .unwrap();
        runtime
            .graph
            .attach_workflow(Arc::new(runtime.clone()))
            .await;
        let registering = runtime.clone();
        let observed = launcher.clone();
        tokio::spawn(async move {
            while observed.0.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                tokio::task::yield_now().await;
            }
            registering
                .register_session(BrowserSession {
                    protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                    session_id: "smoke".into(),
                    daemon_generation: registering.generation.to_string(),
                    active_diagram: Some("main.cmmn".into()),
                    selected_entity_refs: vec![],
                    documents: BTreeMap::new(),
                    dirty_documents: vec![],
                    last_event_id: 0,
                    heartbeat_epoch_ms: now_epoch_ms(),
                })
                .await
                .unwrap();
        });

        let workspace = runtime.graph.open_design_workspace().await.unwrap().0;
        assert_eq!(workspace.project.project_id, runtime.project_id.as_str());
        assert_eq!(
            workspace.root_anchor.diagram_path.as_deref(),
            Some("main.cmmn")
        );
        assert!(workspace.process_candidates.iter().any(|candidate| {
            candidate.name.as_deref() == Some("shop.Order")
                && candidate.composition_state
                    == crate::delivery_protocol::CompositionState::Existing
        }));
        assert!(workspace.process_candidates.iter().any(|candidate| {
            candidate.name.as_deref() == Some("shop.Refund")
                && candidate.composition_state
                    == crate::delivery_protocol::CompositionState::NotCreated
        }));
        assert_eq!(
            workspace.interview.as_ref().unwrap().interview_id,
            "persisted"
        );
        let encoded = serde_json::to_string(&workspace).unwrap();
        assert!(!encoded.contains(runtime.token.as_str()));
        assert!(!encoded.contains("daemonToken"));
        assert_eq!(fs::read(schematics.join("main.cmmn")).unwrap(), root_before);
        assert_eq!(
            fs::read(schematics.join("shop/Order/main.bpmn")).unwrap(),
            process_before
        );
    }

    #[tokio::test]
    async fn synchronization_rejects_foreign_paths_projects_and_stale_revisions() {
        let directory = fixture();
        let server =
            SchematicMcp::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let current = durable_document_revision(directory.path(), "docs/Checkout.md").unwrap();
        let request = |project: &str, path: &str, revision: &str| SynchronizationRequest {
            protocol_version: DELIVERY_PROTOCOL_VERSION.into(),
            project_id: project.into(),
            base_manifest_revision: None,
            documents: vec![crate::delivery_protocol::SynchronizationDocument {
                path: path.into(),
                revision: revision.into(),
                change_kind: "replaced".into(),
            }],
        };
        assert!(
            server
                .synchronize_documents(Parameters(request("other", "docs/Checkout.md", &current)))
                .await
                .is_err()
        );
        assert!(
            server
                .synchronize_documents(Parameters(request("mcp-fixture", "../secret.md", &current)))
                .await
                .is_err()
        );
        assert!(
            server
                .synchronize_documents(Parameters(request(
                    "mcp-fixture",
                    "docs/Checkout.md",
                    "sha256:stale"
                )))
                .await
                .is_err()
        );
        let accepted = server
            .synchronize_documents(Parameters(request(
                "mcp-fixture",
                "docs/Checkout.md",
                &current,
            )))
            .await
            .unwrap()
            .0;
        assert_eq!(accepted.status, GraphRefreshStatus::Queued);
        assert!(accepted.operation_id.is_some());
    }

    #[tokio::test]
    async fn document_notification_refreshes_and_failed_build_keeps_last_revision() {
        let directory = fixture();
        let server =
            SchematicMcp::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let initial = server.summary().await.revision;
        fs::write(
            directory.path().join("schematics/docs/Checkout.md"),
            "# Checkout\nValidate a newly required contract parameter.",
        )
        .unwrap();
        let refreshed = server
            .notify_document_changed("docs/Checkout.md", DocumentChangeKind::Replaced)
            .await;
        assert_eq!(refreshed.status, GraphRefreshStatus::Queued);
        let refreshed = wait_for_refresh(&server).await;
        assert_eq!(refreshed.status, GraphRefreshStatus::Updated);
        assert_eq!(refreshed.retrieval_mode.as_deref(), Some("text"));
        assert_eq!(refreshed.vector_readiness, Some(VectorReadiness::Pending));
        assert!(!refreshed.diagnostic.as_deref().is_some_and(|diagnostic| {
            diagnostic.contains("embedding header")
                || diagnostic.contains("vector retrieval is pending")
        }));
        assert!(refreshed.vector_diagnostics.iter().any(|diagnostic| {
            diagnostic.code == crate::schematic_graph::DiagnosticCode::EmbeddingHeaderMissing
        }));
        let updated = server.summary().await.revision;
        assert_ne!(updated, initial);

        fs::write(
            directory.path().join("schematics/main.cmmn"),
            r#"<cmmn:definitions xmlns:cmmn="x" id="D"><cmmn:task id="Keep"/><cmmn:association id="Stale" sourceRef="Deleted" targetRef="Keep"/></cmmn:definitions>"#,
        )
        .unwrap();
        let warned = server
            .notify_document_changed("main.cmmn", DocumentChangeKind::Replaced)
            .await;
        assert_eq!(warned.status, GraphRefreshStatus::Queued);
        let warned = wait_for_refresh(&server).await;
        assert_eq!(warned.status, GraphRefreshStatus::Updated);
        assert!(
            warned
                .diagnostic
                .as_deref()
                .is_some_and(|message| message.contains("skipped edge Stale"))
        );
        assert_eq!(server.summary().await.entities, 2);
        let before_coalesced = server.summary().await.revision;

        fs::write(
            directory.path().join("schematics/main.md"),
            "# Checkout\nThe newest durable contract wins overlapping refreshes.",
        )
        .unwrap();
        let (first, second) = tokio::join!(
            server.notify_document_changed("main.md", DocumentChangeKind::Replaced),
            server.notify_document_changed("main.md", DocumentChangeKind::Replaced)
        );
        assert_eq!(first.status, GraphRefreshStatus::Queued);
        assert_eq!(second.status, GraphRefreshStatus::Queued);
        let coalesced = wait_for_refresh(&server).await;
        assert!(matches!(
            coalesced.status,
            GraphRefreshStatus::Updated | GraphRefreshStatus::Unchanged
        ));
        let updated = server.summary().await.revision;
        assert_ne!(updated, before_coalesced);

        fs::write(directory.path().join("schematics/main.cmmn"), "<broken>").unwrap();
        let failed = server
            .notify_document_changed("main.cmmn", DocumentChangeKind::Replaced)
            .await;
        assert_eq!(failed.status, GraphRefreshStatus::Queued);
        let failed = wait_for_refresh(&server).await;
        assert_eq!(failed.status, GraphRefreshStatus::Failed);
        assert_eq!(failed.active_revision.as_deref(), Some(updated.as_str()));
        assert_eq!(server.summary().await.revision, updated);
    }

    #[test]
    fn changed_paths_are_confined_and_supported() {
        let directory = fixture();
        assert_eq!(
            validate_changed_path(directory.path(), "docs/Checkout.md").unwrap(),
            "docs/Checkout.md"
        );
        assert!(validate_changed_path(directory.path(), "../secret.md").is_err());
        assert!(validate_changed_path(directory.path(), "/tmp/secret.md").is_err());
        assert!(validate_changed_path(directory.path(), "main.txt").is_err());
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("secret.md"), "secret").unwrap();
            std::os::unix::fs::symlink(outside.path(), directory.path().join("schematics/escape"))
                .unwrap();
            assert!(validate_changed_path(directory.path(), "escape/secret.md").is_err());
        }
    }

    #[tokio::test]
    async fn enqueue_does_not_wait_for_a_slow_graph_build() {
        let directory = fixture();
        let mut options = LoadOptions::deterministic_test();
        options.refresh_delay = std::time::Duration::from_millis(250);
        let server = SchematicMcp::load(directory.path(), options).unwrap();
        fs::write(
            directory.path().join("schematics/main.md"),
            "# Slow build\nThe save acknowledgement stays fast.",
        )
        .unwrap();

        let started = std::time::Instant::now();
        let outcome = server
            .enqueue_refresh(42, "main.md".into(), DocumentChangeKind::Replaced)
            .await;
        assert_eq!(outcome.status, GraphRefreshStatus::Queued);
        assert!(started.elapsed() < std::time::Duration::from_millis(100));
        assert!(matches!(
            server.refresh_status().await.status,
            GraphRefreshStatus::Queued | GraphRefreshStatus::Processing
        ));
        assert_eq!(
            wait_for_refresh(&server).await.status,
            GraphRefreshStatus::Updated
        );
    }

    async fn wait_for_refresh(server: &SchematicMcp) -> GraphRefreshOutcome {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let status = server.refresh_status().await;
                if !matches!(
                    status.status,
                    GraphRefreshStatus::Queued | GraphRefreshStatus::Processing
                ) {
                    return status;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("background graph refresh timed out")
    }
}
