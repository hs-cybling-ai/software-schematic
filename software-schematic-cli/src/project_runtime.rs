#[path = "answer_publication.rs"]
mod answer_publication;
use crate::{
    AppState, Error, Result,
    delivery_protocol::{
        ApplicationLease, BUILD_PLAN_PROTOCOL_VERSION, BrowserSession, BuildClaim,
        BuildContextCitation, BuildContextEntity, BuildContextRelation, BuildPlanEvidence,
        BuildPlanManifest, BuildPlanProgress, BuildPlanRecord, BuildPlanState, BuildPlanSummary,
        BuildRequest, BuildState, BuildUpdate, BuildWorkItem, BuildWorkItemContext,
        BuildWorkItemState, CompleteBuildPlanRequest, CreateBuildPlanRequest,
        DAEMON_PROTOCOL_VERSION, DaemonDiscovery, DaemonHealth, GENERATED_CONTRACT_SCHEMA_VERSION,
        GeneratedContractMetadata, GeneratedContractSubmission, InterviewRecord, ProposalDecision,
        ProposalDecisionKind, ProposalRecord, ProposalResumeSummary, ProposalState, RuntimeEvent,
        RuntimeWorkspaceSnapshot, SemanticBump, SemanticVersion, WorkspaceLaunchState,
        serialize_generated_contract, validate_browser_session, validate_build_plan,
        validate_generated_contract_submission, validate_interview, validate_proposal,
        validate_runtime_workspace,
    },
    schematic_graph::LoadOptions,
    schematic_mcp::SchematicMcp,
};
use rand::RngCore;
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    fs::OpenOptions,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, RwLock};

const MAX_EVENTS: usize = 512;
const SESSION_TIMEOUT_MS: u128 = 90_000;
const WORKSPACE_READY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

pub trait BrowserLauncher: Send + Sync {
    fn open(&self, target: &str) -> std::result::Result<(), String>;
}

#[derive(Default)]
pub struct SystemBrowserLauncher;

impl BrowserLauncher for SystemBrowserLauncher {
    fn open(&self, target: &str) -> std::result::Result<(), String> {
        open::that(target)
            .map(|_| ())
            .map_err(|_| "the system browser could not be opened".into())
    }
}

fn now_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn random_hex(bytes: usize) -> String {
    let mut value = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut value);
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn project_id(project: &Path) -> Result<String> {
    let value = fs::read_to_string(project.join(".ss/project-id"))?;
    let value = value.trim();
    if value.is_empty() {
        return Err(Error::Message(".ss/project-id is empty".into()));
    }
    Ok(value.into())
}

fn root_hash(project: &Path) -> String {
    format!("{:x}", Sha256::digest(project.to_string_lossy().as_bytes()))
}

fn workflow_root(project: &Path) -> PathBuf {
    project.join(".ss/workflows")
}

fn atomic_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(&serde_json::to_vec_pretty(value).unwrap())?;
        file.sync_all()?;
    }
    fs::rename(temporary, path)?;
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| Error::Message(format!("{}: {error}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

enum VersionDecision {
    Resume(Box<BuildPlanRecord>),
    Create(SemanticVersion),
}

fn deterministic_work_item_id(entity_ref: &str) -> String {
    format!(
        "work-{}",
        &format!("{:x}", Sha256::digest(entity_ref.as_bytes()))[..16]
    )
}

pub(crate) fn readable_work_label(
    entity: &crate::schematic_graph::GraphEntity,
    entities: &[crate::schematic_graph::GraphEntity],
    relations: &[crate::schematic_graph::GraphRelation],
) -> String {
    fn name(e: &crate::schematic_graph::GraphEntity) -> Option<String> {
        [Some(e.label.as_str()), e.name.as_deref()]
            .into_iter()
            .flatten()
            .find(|label| {
                !label.trim().is_empty()
                    && Some(*label) != e.source_id.as_deref()
                    && *label != e.id
                    && !label.starts_with("urn:")
                    && !label.contains('#')
            })
            .map(|s| s.trim().to_owned())
            .or_else(|| {
                e.name
                    .as_ref()
                    .filter(|s| {
                        !s.trim().is_empty()
                            && !s.contains('_')
                            && !s.contains('#')
                            && !(s.contains('.') && !s.contains(' '))
                    })
                    .map(|s| s.trim().to_owned())
            })
    }
    let edge = entity.kind == crate::schematic_graph::EntityKind::DiagramEdge;
    let label = if let Some(label) = name(entity) {
        if edge {
            format!("Implement the {} transition", label)
        } else {
            label
        }
    } else if edge {
        let endpoint = |kind| {
            relations
                .iter()
                .find(|r| r.source == entity.id && r.relation_type == kind)
                .and_then(|r| entities.iter().find(|e| e.id == r.target))
                .and_then(name)
        };
        match (endpoint("SOURCE"), endpoint("TARGET")) {
            (Some(source), Some(target)) => format!("Connect “{}” to “{}”", source, target),
            _ => "Clarify the unnamed transition".into(),
        }
    } else {
        let title = entity
            .markdown
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .filter(|t| {
                !t.trim().is_empty()
                    && !t.contains('#')
                    && !t.contains('_')
                    && !t.starts_with("urn:")
            });
        title
            .map(|t| format!("Implement {}", t.trim()))
            .unwrap_or_else(|| "Clarify the unnamed task".into())
    };
    let mut label = label;
    while label.len() > 256 {
        label.pop();
    }
    label
}

pub(crate) fn readable_task_labels(
    record: &BuildPlanRecord,
    entities: &[crate::schematic_graph::GraphEntity],
    relations: &[crate::schematic_graph::GraphRelation],
) -> BTreeMap<String, String> {
    record
        .manifest
        .work_items
        .iter()
        .filter_map(|item| {
            if item.element_type == "integration-verification" {
                return Some((item.work_item_id.clone(), item.label.clone()));
            }
            entities.iter().find(|e| e.id == item.entity_ref).map(|e| {
                (
                    item.work_item_id.clone(),
                    readable_work_label(e, entities, relations),
                )
            })
        })
        .collect()
}

fn build_task_groups(
    envelope: &crate::schematic_graph::PlanScopeEnvelope,
    items: &[BuildWorkItem],
) -> Vec<crate::delivery_protocol::BuildTaskGroup> {
    use std::collections::BTreeSet;
    let entities = envelope
        .targets
        .iter()
        .chain(&envelope.context_only)
        .chain(&envelope.excluded)
        .map(|entity| (entity.id.clone(), entity))
        .collect::<BTreeMap<_, _>>();
    let mut groups = BTreeMap::<String, crate::delivery_protocol::BuildTaskGroup>::new();
    for item in items {
        let mut frontier = BTreeSet::from([item.entity_ref.clone()]);
        let mut seen = BTreeSet::new();
        let mut anchor = envelope.root.id.clone();
        while !frontier.is_empty() {
            if let Some(id) = frontier.iter().find(|id| {
                entities.get(*id).is_some_and(|entity| {
                    let kind = entity.element_type.to_ascii_lowercase();
                    entity.id != envelope.root.id
                        && (entity.kind == crate::schematic_graph::EntityKind::Diagram
                            || [
                                "stage",
                                "caseplanmodel",
                                "subprocess",
                                "process",
                                "participant",
                            ]
                            .iter()
                            .any(|suffix| kind.ends_with(suffix)))
                })
            }) {
                anchor = id.clone();
                break;
            }
            seen.extend(frontier.iter().cloned());
            frontier = envelope
                .relations
                .iter()
                .filter(|relation| {
                    relation.relation_type == "CONTAINS"
                        && frontier.contains(&relation.target)
                        && !seen.contains(&relation.source)
                })
                .map(|relation| relation.source.clone())
                .collect();
        }
        let label = entities
            .get(&anchor)
            .map(|entity| {
                if entity.label.is_empty() {
                    entity.owner_name.clone()
                } else {
                    entity.label.clone()
                }
            })
            .unwrap_or_else(|| envelope.root.label.clone());
        let group = groups.entry(anchor.clone()).or_insert_with(|| {
            crate::delivery_protocol::BuildTaskGroup {
                anchor_ref: anchor.clone(),
                label,
                work_item_ids: vec![],
                context_refs: vec![anchor],
            }
        });
        group.work_item_ids.push(item.work_item_id.clone());
        group.context_refs.push(item.entity_ref.clone());
    }
    for group in groups.values_mut() {
        let local = group.context_refs.iter().cloned().collect::<BTreeSet<_>>();
        // Include only the group's immediate boundary connections, without a recursive expansion.
        for relation in &envelope.relations {
            if matches!(
                relation.relation_type.as_str(),
                "SOURCE" | "TARGET" | "ATTACHED_TO" | "REFERENCES"
            ) && (local.contains(&relation.source) || local.contains(&relation.target))
            {
                group
                    .context_refs
                    .extend([relation.source.clone(), relation.target.clone()]);
            }
        }
        group.context_refs.sort();
        group.context_refs.dedup();
    }
    groups.into_values().collect()
}

fn build_work_items(envelope: &crate::schematic_graph::PlanScopeEnvelope) -> Vec<BuildWorkItem> {
    let target_ids = envelope
        .targets
        .iter()
        .map(|entity| (entity.id.as_str(), deterministic_work_item_id(&entity.id)))
        .collect::<BTreeMap<_, _>>();
    let contract_refs = envelope
        .contract_outputs
        .iter()
        .map(|output| output.entity_ref.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let global_context = envelope
        .context_only
        .iter()
        .map(|entity| entity.id.clone())
        .collect::<Vec<_>>();
    let mut items = envelope
        .targets
        .iter()
        .map(|entity| {
            let contract = contract_refs.contains(entity.id.as_str());
            let mut dependencies = envelope
                .relations
                .iter()
                .filter(|relation| {
                    relation.source == entity.id
                        && matches!(
                            relation.relation_type.as_str(),
                            "SOURCE" | "TARGET" | "ATTACHED_TO"
                        )
                })
                .filter_map(|relation| target_ids.get(relation.target.as_str()).cloned())
                .collect::<Vec<_>>();
            if let Some(composed_diagram) = envelope
                .relations
                .iter()
                .find(|relation| {
                    relation.source == entity.id && relation.relation_type == "REFERENCES"
                })
                .map(|relation| relation.target.clone())
            {
                let mut descendants = std::collections::BTreeSet::from([composed_diagram]);
                loop {
                    let next = envelope
                        .relations
                        .iter()
                        .filter(|relation| {
                            crate::schematic_graph::is_downward_relation(&relation.relation_type)
                                && descendants.contains(&relation.source)
                                && !descendants.contains(&relation.target)
                        })
                        .map(|relation| relation.target.clone())
                        .collect::<Vec<_>>();
                    if next.is_empty() {
                        break;
                    }
                    descendants.extend(next);
                }
                dependencies.extend(
                    descendants
                        .iter()
                        .filter_map(|id| target_ids.get(id.as_str()).cloned()),
                );
            }
            dependencies.sort();
            dependencies.dedup();
            BuildWorkItem {
                modification_policy: crate::delivery_protocol::ModificationPolicy::for_status(
                    entity.implementation_status.map(|status| status.as_str()),
                ),
                work_item_id: deterministic_work_item_id(&entity.id),
                entity_ref: entity.id.clone(),
                label: readable_work_label(
                    entity,
                    &envelope
                        .targets
                        .iter()
                        .chain(&envelope.context_only)
                        .chain(&envelope.excluded)
                        .cloned()
                        .collect::<Vec<_>>(),
                    &envelope.relations,
                ),
                element_type: entity.element_type.clone(),
                phase: if contract { 2 } else { 1 },
                depends_on: dependencies,
                context_refs: global_context.clone(),
                generated_contract: contract,
                baseline: Default::default(),
            }
        })
        .collect::<Vec<_>>();
    let mut ordered = Vec::with_capacity(items.len());
    let mut resolved = std::collections::BTreeSet::new();
    while !items.is_empty() {
        let index = items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.depends_on
                    .iter()
                    .all(|dependency| resolved.contains(dependency))
            })
            .min_by_key(|(_, item)| (item.phase, item.work_item_id.clone()))
            .map(|(index, _)| index)
            .unwrap_or_else(|| {
                items
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, item)| (item.phase, item.work_item_id.clone()))
                    .map(|(index, _)| index)
                    .expect("items is non-empty")
            });
        let mut item = items.remove(index);
        item.depends_on
            .retain(|dependency| resolved.contains(dependency));
        resolved.insert(item.work_item_id.clone());
        ordered.push(item);
    }
    items = ordered;
    let dependencies = items
        .iter()
        .map(|item| item.work_item_id.clone())
        .collect::<Vec<_>>();
    items.push(BuildWorkItem {
        modification_policy: crate::delivery_protocol::ModificationPolicy::Automatic,
        work_item_id: "work-integration".into(),
        entity_ref: envelope.root.id.clone(),
        label: format!("Verify {} integration", envelope.root.label),
        element_type: "integration-verification".into(),
        phase: 3,
        depends_on: dependencies,
        context_refs: global_context,
        generated_contract: false,
        baseline: Default::default(),
    });
    for item in &mut items {
        item.baseline = crate::delivery_protocol::BuildBaseline {
            behavior: item.label.clone(),
            checks: vec!["baseline".into()],
            exclusions: vec!["Unmodeled replay, alternate flows, speculative stubs, duplicate services, and optional polish".into()],
        };
    }
    for group in build_task_groups(envelope, &items) {
        for item in &mut items {
            if group.work_item_ids.contains(&item.work_item_id) {
                item.context_refs = group.context_refs.clone();
            }
        }
    }
    items
}

#[derive(Default)]
pub struct WorkflowStore {
    root: PathBuf,
    project_id: String,
    proposals: BTreeMap<String, ProposalRecord>,
    interviews: BTreeMap<String, InterviewRecord>,
    build: Option<BuildRequest>,
    builds: BTreeMap<String, BuildPlanRecord>,
    build_versions: BTreeMap<String, SemanticVersion>,
    current_plan_id: Option<String>,
}

impl WorkflowStore {
    pub fn open(project: &Path) -> Result<Self> {
        let root = workflow_root(project);
        fs::create_dir_all(root.join("proposals"))?;
        fs::create_dir_all(root.join("interviews"))?;
        fs::create_dir_all(root.join("builds"))?;
        let mut store = Self {
            root,
            project_id: project_id(project)?,
            proposals: BTreeMap::new(),
            interviews: BTreeMap::new(),
            build: None,
            builds: BTreeMap::new(),
            build_versions: BTreeMap::new(),
            current_plan_id: None,
        };
        store.load_and_recover()?;
        Ok(store)
    }

    fn load_and_recover(&mut self) -> Result<()> {
        for entry in fs::read_dir(self.root.join("proposals"))? {
            let path = entry?.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            if let Some(mut proposal) = read_json::<ProposalRecord>(&path)? {
                validate_proposal(&proposal).map_err(Error::Message)?;
                if proposal.project_id != self.project_id {
                    return Err(Error::Message(
                        "workflow proposal belongs to another project".into(),
                    ));
                }
                if matches!(proposal.state, ProposalState::Applying) {
                    proposal.state = ProposalState::RolledBack;
                    proposal.state_revision += 1;
                    proposal.diagnostic = Some("daemon restarted during live application; durable success was not recorded".into());
                    proposal.updated_at_epoch_ms = now_epoch_ms();
                    atomic_json(&path, &proposal)?;
                }
                self.proposals
                    .insert(proposal.proposal_id.clone(), proposal);
            }
        }
        for entry in fs::read_dir(self.root.join("interviews"))? {
            let path = entry?.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            if let Some(interview) = read_json::<InterviewRecord>(&path)? {
                validate_interview(&interview).map_err(Error::Message)?;
                if interview.project_id != self.project_id {
                    return Err(Error::Message(
                        "workflow interview belongs to another project".into(),
                    ));
                }
                self.interviews
                    .insert(interview.interview_id.clone(), interview);
            }
        }
        self.build = read_json(&self.root.join("play.json"))?;
        let graph_path = self.root.join("builds.grafeo");
        let _ = fs::remove_file(graph_path.with_extension("pending"));
        self.current_plan_id = crate::workflow_graph::load_focus(&graph_path)?;
        self.build_versions = crate::workflow_graph::load_versions(&graph_path)?;
        if let Some(records) = crate::workflow_graph::load(&graph_path)? {
            self.builds = records;
        } else {
            for entry in fs::read_dir(self.root.join("builds"))? {
                let directory = entry?.path();
                if !directory.is_dir() {
                    continue;
                }
                let manifest = read_json::<BuildPlanManifest>(&directory.join("manifest.json"))?
                    .ok_or_else(|| {
                        Error::Message(
                            "legacy plan missing manifest; repair before migration".into(),
                        )
                    })?;
                let progress = read_json::<BuildPlanProgress>(&directory.join("progress.json"))?
                    .ok_or_else(|| {
                        Error::Message(
                            "legacy plan missing progress; repair before migration".into(),
                        )
                    })?;
                let evidence = read_json::<BuildPlanEvidence>(&directory.join("evidence.json"))?
                    .ok_or_else(|| {
                        Error::Message(
                            "legacy plan missing evidence; repair before migration".into(),
                        )
                    })?;
                let record = BuildPlanRecord {
                    chat: Default::default(),
                    suspended: false,
                    suspended_source_revision: None,
                    suspension_source_inventory: None,
                    task_labels: BTreeMap::new(),
                    manifest,
                    progress,
                    evidence,
                };
                validate_build_plan(&record, &self.project_id).map_err(Error::Message)?;
                if self.builds.values().any(|old| {
                    old.manifest.scope_ref == record.manifest.scope_ref
                        && old.manifest.version == record.manifest.version
                }) {
                    return Err(Error::Message(
                        "conflicting legacy build versions; repair before migration".into(),
                    ));
                }
                if self
                    .builds
                    .insert(record.manifest.plan_id.clone(), record)
                    .is_some()
                {
                    return Err(Error::Message(
                        "duplicate legacy plan ID; repair before migration".into(),
                    ));
                }
            }
            crate::workflow_graph::save_with_versions(
                &graph_path,
                &self.builds,
                &self.build_versions,
                self.current_plan_id.as_deref(),
            )?;
        }
        if self.current_plan_id.is_none() {
            self.current_plan_id = self
                .builds
                .values()
                .filter(|r| {
                    r.progress.active_claim.is_some()
                        || r.progress.execution.tracking.finalization_token.is_some()
                })
                .max_by_key(|r| r.progress.updated_at_epoch_ms)
                .map(|r| r.manifest.plan_id.clone())
                .or_else(|| {
                    self.build.as_ref().and_then(|request| {
                        self.builds
                            .contains_key(&request.request_id)
                            .then(|| request.request_id.clone())
                    })
                });
        }
        for record in self.builds.values_mut() {
            validate_build_plan(record, &self.project_id).map_err(Error::Message)?;
            let finalization_interrupted = record
                .progress
                .execution
                .tracking
                .finalization_token
                .take()
                .is_some();
            if let Some(claim) = record.progress.active_claim.take() {
                record
                    .progress
                    .work_item_states
                    .insert(claim.work_item_id, BuildWorkItemState::Pending);
                record.progress.state = BuildPlanState::Ready;
                record.progress.progress_revision += 1;
                record.progress.diagnostic =
                    Some("Worker interrupted by runtime restart; claim again to resume".into());
                if record.progress.execution.pause_requested {
                    record.progress.execution.paused = true;
                }
            }
            if finalization_interrupted {
                record.progress.progress_revision += 1;
                record.progress.diagnostic = Some("Final verification interrupted by runtime restart; begin finalization again to resume".into());
            }
            if record.progress.active_claim.is_none() {
                let tracking = &mut record.progress.execution.tracking;
                let mut interrupted = std::mem::take(&mut tracking.active_steps);
                if let Some(id) = tracking.active_step.take() {
                    if !interrupted.contains(&id) {
                        interrupted.push(id);
                    }
                }
                for id in interrupted {
                    let result = tracking.results.entry(id).or_default();
                    if result.state == "active" {
                        result.state = if result.skip_requested {
                            "skipped"
                        } else {
                            "pending"
                        }
                        .into();
                    }
                }
                tracking.step_started_at_epoch_ms = None;
            }
            if record.progress.execution.pause_requested {
                record.progress.execution.paused = true;
            }
        }
        crate::workflow_graph::save_with_versions(
            &graph_path,
            &self.builds,
            &self.build_versions,
            self.current_plan_id.as_deref(),
        )?;
        if self.builds.is_empty()
            && self.build_versions.is_empty()
            && let Some(legacy) = self.build.clone()
        {
            let migrated = self.migrate_legacy_build(&legacy)?;
            self.save_plan(migrated)?;
        }
        self.prune()?;
        Ok(())
    }

    fn migrate_legacy_build(&self, legacy: &BuildRequest) -> Result<BuildPlanRecord> {
        let exact = legacy.project_id == self.project_id
            && legacy.protocol_version == DAEMON_PROTOCOL_VERSION
            && !legacy.diagram_path.is_empty()
            && !Path::new(&legacy.diagram_path).is_absolute()
            && !legacy.diagram_path.contains("..")
            && legacy.source_revision.starts_with("sha256:")
            && legacy.graph_revision.starts_with("sha256:")
            && matches!(legacy.state, BuildState::Ready | BuildState::Building);
        let identity = format!(
            "{}:{}",
            legacy.diagram_path,
            legacy.selected_entity_ref.as_deref().unwrap_or("diagram")
        );
        let hash = format!("{:x}", Sha256::digest(identity.as_bytes()));
        let plan_id = format!("legacy-{}", &hash[..24]);
        let scope_ref = format!("urn:ssw:{}:legacy#{}", self.project_id, &hash[..16]);
        let work_item = BuildWorkItem {
            modification_policy: crate::delivery_protocol::ModificationPolicy::Ask,
            work_item_id: "work-legacy".into(),
            entity_ref: scope_ref.clone(),
            label: legacy
                .selected_entity_ref
                .clone()
                .unwrap_or_else(|| legacy.diagram_path.clone()),
            element_type: "legacy-play-selection".into(),
            phase: 1,
            depends_on: vec![],
            context_refs: vec![],
            generated_contract: false,
            baseline: Default::default(),
        };
        let state = if exact {
            BuildPlanState::Ready
        } else {
            BuildPlanState::Stale
        };
        Ok(BuildPlanRecord {
            chat: Default::default(),
            suspended: false,
            suspended_source_revision: None,
            suspension_source_inventory: None,
            task_labels: BTreeMap::new(),
            manifest: BuildPlanManifest {
                task_groups: vec![],
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: plan_id.clone(),
                project_id: self.project_id.clone(),
                scope_ref,
                scope_label: work_item.label.clone(),
                version: SemanticVersion::new(1, 0, 0),
                scope_contract_revision: format!(
                    "sha256:{:x}",
                    Sha256::digest(serde_json::to_vec(legacy).unwrap_or_default())
                ),
                source_manifest_revision: legacy.source_revision.clone(),
                graph_revision: legacy.graph_revision.clone(),
                diagram_path: legacy.diagram_path.clone(),
                selected_entity_ref: legacy.selected_entity_ref.clone(),
                work_items: vec![work_item],
                context_refs: vec![],
                excluded_refs: vec![],
                contract_outputs: vec![],
                created_at_epoch_ms: legacy.updated_at_epoch_ms,
            },
            progress: BuildPlanProgress {
                execution: Default::default(),
                permissions: BTreeMap::new(),
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: plan_id.clone(),
                progress_revision: 1,
                state,
                work_item_states: BTreeMap::from([(
                    "work-legacy".into(),
                    if exact {
                        BuildWorkItemState::Pending
                    } else {
                        BuildWorkItemState::Stale
                    },
                )]),
                active_claim: None,
                diagnostic: (!exact).then(|| {
                    "legacy Play request could not be tied safely to the current published graph"
                        .into()
                }),
                updated_at_epoch_ms: now_epoch_ms(),
            },
            evidence: BuildPlanEvidence {
                node_status_transitions: BTreeMap::new(),
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id,
                evidence_revision: 1,
                items: BTreeMap::new(),
                changed_paths: legacy
                    .changed_paths
                    .iter()
                    .filter(|path| {
                        !Path::new(path).is_absolute()
                            && !path.contains("..")
                            && !path.contains("://")
                    })
                    .cloned()
                    .collect(),
                checks: legacy.checks.clone(),
                generated_contracts: vec![],
                completion_graph_revision: None,
            },
        })
    }

    pub fn save_interview(&mut self, record: InterviewRecord) -> Result<()> {
        validate_interview(&record).map_err(Error::Message)?;
        if record.project_id != self.project_id {
            return Err(Error::Message(
                "interview belongs to another project".into(),
            ));
        }
        for prior in self.interviews.keys().cloned().collect::<Vec<_>>() {
            let path = self.root.join("interviews").join(format!("{prior}.json"));
            if path.exists() {
                fs::remove_file(path)?;
            }
        }
        self.interviews.clear();
        atomic_json(
            &self
                .root
                .join("interviews")
                .join(format!("{}.json", record.interview_id)),
            &record,
        )?;
        self.interviews.insert(record.interview_id.clone(), record);
        self.prune()
    }

    pub fn interview(&self, id: &str) -> Option<InterviewRecord> {
        self.interviews.get(id).cloned()
    }

    pub fn current_interview(&self) -> Option<InterviewRecord> {
        self.interviews.values().next_back().cloned()
    }

    pub fn current_proposal_summary(&self) -> Option<ProposalResumeSummary> {
        self.proposals
            .values()
            .find(|proposal| !proposal.state.terminal())
            .map(ProposalResumeSummary::from)
    }

    pub fn save_build(&mut self, request: BuildRequest) -> Result<BuildRequest> {
        if request.project_id != self.project_id
            || request.protocol_version != DAEMON_PROTOCOL_VERSION
        {
            return Err(Error::Message(
                "build request belongs to another project or protocol".into(),
            ));
        }
        atomic_json(&self.root.join("play.json"), &request)?;
        self.build = Some(request.clone());
        Ok(request)
    }

    pub fn build(&self) -> Option<BuildRequest> {
        self.build.clone()
    }

    pub fn projected_build(&self) -> Option<BuildRequest> {
        let request = self.build.clone()?;
        let Some(plan) = self.builds.get(&request.request_id) else {
            return Some(request);
        };
        Some(BuildRequest {
            request_id: plan.manifest.plan_id.clone(),
            diagram_path: plan.manifest.diagram_path.clone(),
            source_revision: plan.manifest.source_manifest_revision.clone(),
            graph_revision: plan.manifest.graph_revision.clone(),
            selected_entity_ref: plan.manifest.selected_entity_ref.clone(),
            request_revision: plan.progress.progress_revision,
            state: match plan.progress.state {
                BuildPlanState::Ready => BuildState::Ready,
                BuildPlanState::Building => BuildState::Building,
                BuildPlanState::Complete => BuildState::Complete,
                BuildPlanState::Failed => BuildState::Failed,
                BuildPlanState::Stale => BuildState::Stale,
            },
            changed_paths: plan.evidence.changed_paths.clone(),
            checks: plan.evidence.checks.clone(),
            diagnostic: plan.progress.diagnostic.clone().or_else(|| {
                Some(format!(
                    "{} version {}",
                    plan.manifest.scope_label, plan.manifest.version
                ))
            }),
            updated_at_epoch_ms: plan.progress.updated_at_epoch_ms,
            ..request
        })
    }

    pub fn update_build(&mut self, update: BuildUpdate) -> Result<BuildRequest> {
        let request = self
            .build
            .as_mut()
            .ok_or_else(|| Error::Message("no Play request is active".into()))?;
        if request.request_id != update.request_id
            || request.request_revision != update.expected_request_revision
        {
            return Err(Error::Message("Play request revision conflict".into()));
        }
        let allowed = matches!(
            (&request.state, &update.state),
            (BuildState::Ready, BuildState::Building)
                | (BuildState::Building, BuildState::Complete)
                | (BuildState::Building, BuildState::Failed)
        );
        if !allowed {
            return Err(Error::Message("invalid Play request transition".into()));
        }
        request.state = update.state;
        request.request_revision += 1;
        request.changed_paths = update.changed_paths;
        request.checks = update.checks;
        request.diagnostic = update.diagnostic;
        request.updated_at_epoch_ms = now_epoch_ms();
        let request = request.clone();
        atomic_json(&self.root.join("play.json"), &request)?;
        Ok(request)
    }

    #[cfg(test)]
    fn version_decision(
        &self,
        scope_ref: &str,
        scope_contract_revision: &str,
        bump: Option<SemanticBump>,
        expected_prior_version: Option<&SemanticVersion>,
    ) -> Result<VersionDecision> {
        self.version_decision_for_chat(
            scope_ref,
            scope_contract_revision,
            bump,
            expected_prior_version,
            "legacy",
        )
    }

    fn version_decision_for_chat(
        &self,
        scope_ref: &str,
        scope_contract_revision: &str,
        bump: Option<SemanticBump>,
        expected_prior_version: Option<&SemanticVersion>,
        chat_id: &str,
    ) -> Result<VersionDecision> {
        let mut prior = self
            .builds
            .values()
            .filter(|record| record.manifest.scope_ref == scope_ref)
            .collect::<Vec<_>>();
        prior.sort_by_key(|record| record.manifest.version.components().unwrap_or((0, 0, 0)));
        let latest_record = prior.iter().rev().find(|r| r.chat.id == chat_id).copied();
        let latest_version = self
            .build_versions
            .get(scope_ref)
            .or_else(|| prior.last().map(|r| &r.manifest.version));
        let Some(latest_version) = latest_version else {
            if bump.is_some() {
                return Err(Error::Message(
                    "a new scope starts at version 1.0.0 without a version bump".into(),
                ));
            }
            return Ok(VersionDecision::Create(SemanticVersion::new(1, 0, 0)));
        };
        if let Some(latest) = latest_record {
            if latest.manifest.scope_contract_revision == scope_contract_revision
                && matches!(
                    latest.progress.state,
                    BuildPlanState::Ready | BuildPlanState::Building | BuildPlanState::Failed
                )
            {
                if bump.is_some() {
                    return Err(Error::Message(
                        "the unchanged incomplete scope must resume its existing version".into(),
                    ));
                }
                return Ok(VersionDecision::Resume(Box::new((*latest).clone())));
            }
        }
        let explicit_bump = bump.is_some();
        let bump = bump.unwrap_or(SemanticBump::Fix);
        if (explicit_bump || expected_prior_version.is_some())
            && expected_prior_version != Some(latest_version)
        {
            return Err(Error::Message(format!(
                "semantic version base is stale; latest version is {}",
                latest_version
            )));
        }
        Ok(VersionDecision::Create(
            latest_version
                .bumped(bump)
                .ok_or_else(|| Error::Message("semantic version overflow".into()))?,
        ))
    }

    pub fn save_plan(&mut self, mut record: BuildPlanRecord) -> Result<BuildPlanRecord> {
        let previous_focus = self.current_plan_id.clone();
        validate_build_plan(&record, &self.project_id).map_err(Error::Message)?;
        if let Some(existing) = self.builds.get(&record.manifest.plan_id) {
            if existing.manifest != record.manifest {
                return Err(Error::Message("build-plan manifests are immutable".into()));
            }
            return Ok(existing.clone());
        }
        if self.builds.values().any(|existing| {
            existing.manifest.scope_ref == record.manifest.scope_ref
                && existing.manifest.version == record.manifest.version
        }) {
            return Err(Error::Message(
                "build-plan version already exists for this scope".into(),
            ));
        }
        if self
            .build_versions
            .get(&record.manifest.scope_ref)
            .is_some_and(|v| v.components() >= record.manifest.version.components())
        {
            return Err(Error::Message(
                "build version has already been used for this root".into(),
            ));
        }
        if matches!(
            record.progress.state,
            BuildPlanState::Complete | BuildPlanState::Stale
        ) {
            record.suspended = true;
        } else {
            self.current_plan_id = Some(record.manifest.plan_id.clone());
        }
        if let Err(error) = self.persist_mutable_plan(&mut record) {
            self.current_plan_id = previous_focus;
            return Err(error);
        }
        self.builds
            .insert(record.manifest.plan_id.clone(), record.clone());
        self.prune()?;
        Ok(record)
    }

    pub fn plans(&self) -> Vec<BuildPlanSummary> {
        let mut plans = self
            .builds
            .values()
            .map(|record| {
                let mut summary = BuildPlanSummary::from(record);
                summary.is_current = !record.suspended
                    && !matches!(
                        record.progress.state,
                        BuildPlanState::Complete | BuildPlanState::Stale
                    );
                summary
            })
            .collect::<Vec<_>>();
        plans.sort_by(|left, right| {
            left.state
                .terminal()
                .cmp(&right.state.terminal())
                .then_with(|| right.updated_at_epoch_ms.cmp(&left.updated_at_epoch_ms))
                .then_with(|| left.plan_id.cmp(&right.plan_id))
        });
        plans
    }

    pub fn plan(&self, selector: &str) -> Result<BuildPlanRecord> {
        if let Some(record) = self.builds.get(selector) {
            return Ok(record.clone());
        }
        let Some((scope, version)) = selector.rsplit_once('@') else {
            return Err(Error::Message(
                "build plan not found; use plan ID or scope@version".into(),
            ));
        };
        let matches = self
            .builds
            .values()
            .filter(|record| {
                record.manifest.scope_ref == scope && record.manifest.version.0 == version
            })
            .cloned()
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [record] => Ok(record.clone()),
            [] => Err(Error::Message("build plan not found".into())),
            _ => Err(Error::Message("build plan selector is ambiguous".into())),
        }
    }

    fn persist_mutable_plan(&mut self, record: &mut BuildPlanRecord) -> Result<()> {
        if record.progress.active_claim.is_none()
            && record
                .progress
                .execution
                .tracking
                .finalization_token
                .is_none()
        {
            let tracking = &mut record.progress.execution.tracking;
            let mut interrupted = std::mem::take(&mut tracking.active_steps);
            if let Some(id) = tracking.active_step.take() {
                if !interrupted.contains(&id) {
                    interrupted.push(id);
                }
            }
            for id in interrupted {
                let result = tracking.results.entry(id).or_default();
                if result.state == "active" {
                    result.state = if result.skip_requested {
                        "skipped"
                    } else {
                        "pending"
                    }
                    .into();
                }
            }
            tracking.step_started_at_epoch_ms = None;
        }
        let old = self.builds.get(&record.manifest.plan_id);
        let kind = if old.is_none() {
            "created"
        } else if record.progress.state == BuildPlanState::Complete {
            "planCompleted"
        } else if record.progress.state == BuildPlanState::Stale {
            "scopeStale"
        } else if old.is_some_and(|old| {
            old.evidence.generated_contracts != record.evidence.generated_contracts
        }) {
            "contractPublished"
        } else if old.is_some_and(|old| old.evidence.items != record.evidence.items) {
            "checksAndTaskResult"
        } else if old.is_some_and(|old| old.progress.active_claim.is_none())
            && record.progress.active_claim.is_some()
        {
            "claimed"
        } else if old.is_some_and(|old| old.progress.permissions != record.progress.permissions) {
            "permissionChanged"
        } else {
            "progress"
        };
        let revision = record.progress.progress_revision;
        if record
            .progress
            .execution
            .events
            .last()
            .is_none_or(|event| event.revision != revision)
        {
            record
                .progress
                .execution
                .events
                .push(crate::delivery_protocol::BuildEvent {
                    step_id: record.progress.execution.tracking.active_step.clone(),
                    revision,
                    at_epoch_ms: now_epoch_ms(),
                    kind: kind.into(),
                    work_item_id: record
                        .progress
                        .active_claim
                        .as_ref()
                        .map(|claim| claim.work_item_id.clone())
                        .or_else(|| {
                            old.and_then(|old| {
                                old.progress
                                    .active_claim
                                    .as_ref()
                                    .map(|claim| claim.work_item_id.clone())
                            })
                        }),
                });
        }
        if record.progress.execution.events.len() > 1000 {
            record.progress.execution.events.remove(0);
        }
        validate_build_plan(record, &self.project_id).map_err(Error::Message)?;
        if record.chat.id.trim().is_empty()
            || record.chat.id.len() > 256
            || record.chat.name.trim().is_empty()
            || record.chat.name.len() > 256
        {
            return Err(Error::Message(
                "chat identity and name must be nonempty and at most 256 bytes".into(),
            ));
        }
        if old.is_some_and(|old| old.chat != record.chat) {
            return Err(Error::Message("plan chat ownership is immutable".into()));
        }
        let activating = !record.suspended
            && !matches!(
                record.progress.state,
                BuildPlanState::Complete | BuildPlanState::Stale
            )
            && old.is_none_or(|old| old.suspended);
        let mut candidate = self.builds.clone();
        if activating {
            let (source_revision, inventory) = self.source_snapshot()?;
            for sibling in candidate.values_mut().filter(|r| {
                r.chat.id == record.chat.id
                    && r.manifest.plan_id != record.manifest.plan_id
                    && !r.suspended
                    && !matches!(
                        r.progress.state,
                        BuildPlanState::Complete | BuildPlanState::Stale
                    )
            }) {
                sibling.suspended = true;
                sibling.suspended_source_revision = Some(source_revision.clone());
                sibling.suspension_source_inventory = Some(inventory.clone());
                sibling.progress.execution.pause_requested = true;
                sibling.progress.execution.paused = !Self::has_worker(sibling);
                sibling.progress.execution.control_revision += 1;
                sibling.progress.progress_revision += 1;
                sibling.progress.updated_at_epoch_ms = now_epoch_ms();
                sibling
                    .progress
                    .execution
                    .events
                    .push(crate::delivery_protocol::BuildEvent {
                        revision: sibling.progress.progress_revision,
                        at_epoch_ms: now_epoch_ms(),
                        kind: "planSuspended".into(),
                        work_item_id: None,
                        step_id: None,
                    });
                if sibling.progress.execution.events.len() > 1000 {
                    sibling.progress.execution.events.remove(0);
                }
            }
        }
        if record.progress.execution.paused
            && !Self::has_worker(record)
            && old.is_none_or(|old| {
                !old.progress.execution.paused || old.suspended_source_revision.is_none()
            })
        {
            let (revision, inventory) = self.source_snapshot()?;
            record.suspended_source_revision = Some(revision);
            record.suspension_source_inventory = Some(inventory);
        }
        candidate.insert(record.manifest.plan_id.clone(), record.clone());
        crate::workflow_graph::save_with_versions(
            &self.root.join("builds.grafeo"),
            &candidate,
            &self.build_versions,
            self.current_plan_id.as_deref(),
        )?;
        self.builds = candidate;
        Ok(())
    }

    fn has_worker(record: &BuildPlanRecord) -> bool {
        record.progress.active_claim.is_some()
            || record
                .progress
                .execution
                .tracking
                .finalization_token
                .is_some()
    }

    fn chat_execution_available(&self, record: &BuildPlanRecord) -> Result<()> {
        if self.builds.values().any(|r| {
            r.chat.id == record.chat.id
                && r.manifest.plan_id != record.manifest.plan_id
                && Self::has_worker(r)
        }) {
            return Err(Error::Message(
                "Another plan in this chat is still executing; wait for its safe pause checkpoint"
                    .into(),
            ));
        }
        Ok(())
    }

    // Hash source contents, including untracked source files, without following symlinks.
    // Git's ignore rules keep dependencies/build products out; non-Git projects use a bounded exclusion list.
    fn source_snapshot(
        &self,
    ) -> Result<(String, crate::delivery_protocol::SuspensionSourceInventory)> {
        let project = self
            .root
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| Error::Message("invalid workflow root".into()))?;
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(project)
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
                ".",
            ])
            .output();
        let mut paths = std::collections::BTreeSet::new();
        if let Ok(output) = output
            && output.status.success()
        {
            for path in output.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()) {
                let path = PathBuf::from(
                    String::from_utf8(path.to_vec())
                        .map_err(|_| Error::Message("source path is not UTF-8".into()))?,
                );
                if !path.components().any(|c| {
                    matches!(
                        c.as_os_str().to_str(),
                        Some(
                            ".ss"
                                | ".git"
                                | "node_modules"
                                | "target"
                                | "dist"
                                | "schematics"
                                | ".DS_Store"
                        )
                    )
                }) {
                    paths.insert(path);
                }
            }
        } else {
            fn visit(
                root: &Path,
                dir: &Path,
                paths: &mut std::collections::BTreeSet<PathBuf>,
            ) -> Result<()> {
                for entry in fs::read_dir(dir)? {
                    let entry = entry?;
                    let kind = entry.file_type()?;
                    if matches!(
                        entry.file_name().to_str(),
                        Some(
                            ".ss"
                                | ".git"
                                | "node_modules"
                                | "target"
                                | "dist"
                                | "schematics"
                                | ".DS_Store"
                        )
                    ) {
                        continue;
                    }
                    if kind.is_dir() {
                        visit(root, &entry.path(), paths)?;
                    } else {
                        paths.insert(entry.path().strip_prefix(root).unwrap().to_owned());
                    }
                }
                Ok(())
            }
            visit(project, project, &mut paths)?;
        }
        let mut hash = Sha256::new();
        let mut files = BTreeMap::new();
        for relative in paths {
            let mut file_hash = Sha256::new();
            let mut record_bytes = |bytes: &[u8]| {
                hash.update(bytes);
                file_hash.update(bytes);
            };
            let path_name = relative.to_string_lossy().into_owned();
            record_bytes(path_name.as_bytes());
            record_bytes(&[0]);
            let path = project.join(relative);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    record_bytes(b"symlink");
                    record_bytes(fs::read_link(path)?.to_string_lossy().as_bytes());
                }
                Ok(meta) if meta.is_file() => {
                    record_bytes(b"file");
                    let mut file = fs::File::open(path)?;
                    let mut buffer = [0u8; 64 * 1024];
                    loop {
                        let count = file.read(&mut buffer)?;
                        if count == 0 {
                            break;
                        }
                        record_bytes(&buffer[..count]);
                    }
                }
                Ok(_) => {
                    record_bytes(b"other");
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    record_bytes(b"deleted");
                }
                Err(e) => return Err(e.into()),
            }
            record_bytes(&[0]);
            files.insert(path_name, format!("{:x}", file_hash.finalize()));
        }
        Ok((
            format!("sha256:{:x}", hash.finalize()),
            crate::delivery_protocol::SuspensionSourceInventory {
                root: project.display().to_string(),
                files,
            },
        ))
    }

    pub fn control_plan(
        &mut self,
        request: crate::delivery_protocol::BuildControlRequest,
    ) -> Result<BuildPlanRecord> {
        use crate::delivery_protocol::BuildControlAction as Action;
        let previous_focus = self.current_plan_id.clone();
        let mut record = self.plan(&request.plan_id)?;
        if record.progress.progress_revision != request.expected_progress_revision {
            return Err(Error::Message(
                "build plan progress revision conflict; fetch current plan".into(),
            ));
        }
        if matches!(
            record.progress.state,
            BuildPlanState::Complete | BuildPlanState::Stale
        ) {
            return Err(Error::Message(
                "cannot control a complete or stale plan".into(),
            ));
        }
        if matches!(request.action, Action::SelectPlan | Action::Resume)
            && (record.suspended || record.progress.execution.paused)
        {
            let (current_revision, current) = self.source_snapshot()?;
            let saved = record.suspension_source_inventory.as_ref();
            if record.suspended_source_revision.as_ref() != Some(&current_revision)
                || saved.is_some_and(|saved| saved.root != current.root)
            {
                let detail = match saved {
                    Some(saved) => {
                        let paths: std::collections::BTreeSet<_> =
                            saved.files.keys().chain(current.files.keys()).collect();
                        let mut changed = paths.into_iter().filter_map(|path| {
                            match (saved.files.get(path), current.files.get(path)) {
                                (Some(a), Some(b)) if a == b => None,
                                (Some(_), Some(_)) => Some(("modified", path)),
                                (None, Some(_)) => Some(("added", path)),
                                (Some(_), None) => Some(("removed", path)),
                                (None, None) => None,
                            }
                        });
                        let shown = changed
                            .by_ref()
                            .take(12)
                            .map(|(kind, path)| format!("{kind} {path:?}"))
                            .collect::<Vec<_>>();
                        format!(
                            "Saved root: {:?}; current root: {:?}; changed paths: {}{}.",
                            saved.root,
                            current.root,
                            shown.join(", "),
                            if changed.next().is_some() {
                                ", …"
                            } else {
                                ""
                            }
                        )
                    }
                    None => format!(
                        "Current root: {:?}; the saved revision has no file inventory.",
                        current.root
                    ),
                };
                let diagnostic = format!(
                    "Source changed or suspension snapshot is unavailable; replan and revalidate approvals and tests. Prior evidence is retained on the saved revision. {detail}"
                );
                self.mark_plan_stale(&record.manifest.plan_id, &diagnostic)?;
                return Err(Error::Message(diagnostic));
            }
        }
        if matches!(request.action, Action::BeginFinalization) {
            self.chat_execution_available(&record)?;
        }
        let tracking_worker = crate::build_tracking::worker_action(&request.action);
        let worker_action = tracking_worker
            || matches!(
                request.action,
                Action::Heartbeat
                    | Action::Checkpoint
                    | Action::Ask { .. }
                    | Action::AcknowledgeAnswer { .. }
                    | Action::EstablishBaseline { .. }
            );
        let claim = record.progress.active_claim.clone();
        if worker_action
            && !((tracking_worker
                || matches!(request.action, Action::Heartbeat | Action::Checkpoint))
                && request.claim_token.is_some()
                && request.claim_token == record.progress.execution.tracking.finalization_token)
            && claim
                .as_ref()
                .is_none_or(|claim| Some(&claim.claim_token) != request.claim_token.as_ref())
        {
            return Err(Error::Message(
                "control requires the current work-item claim token".into(),
            ));
        }
        let event_step = match &request.action {
            Action::Activity {
                step_id: Some(step_id),
                ..
            } => Some(step_id.clone()),
            Action::StartStep { step_id }
            | Action::ReportStep { step_id, .. }
            | Action::SkipStep { step_id, .. } => Some(step_id.clone()),
            Action::Guide { step_id, .. } => step_id.clone(),
            Action::AcknowledgeGuidance { guidance_id, .. } => record
                .progress
                .execution
                .tracking
                .guidance
                .iter()
                .find(|g| &g.id == guidance_id)
                .and_then(|g| g.step_id.clone()),
            _ => record.progress.execution.tracking.active_step.clone(),
        };
        let event_task = match &request.action {
            Action::Guide { work_item_id, .. } => work_item_id.clone(),
            Action::StartStep { step_id }
            | Action::ReportStep { step_id, .. }
            | Action::SkipStep { step_id, .. } => record
                .progress
                .execution
                .tracking
                .steps
                .iter()
                .find(|s| &s.id == step_id)
                .and_then(|s| s.work_item_id.clone()),
            Action::SetEnabled { work_item_id, .. }
            | Action::FinishMvp { work_item_id }
            | Action::Ask { work_item_id, .. }
            | Action::EstablishBaseline { work_item_id, .. } => Some(work_item_id.clone()),
            Action::Answer { question_id, .. } | Action::AcknowledgeAnswer { question_id } => {
                record
                    .progress
                    .execution
                    .questions
                    .iter()
                    .find(|q| &q.id == question_id)
                    .map(|q| q.work_item_id.clone())
            }
            _ => claim.as_ref().map(|c| c.work_item_id.clone()),
        };
        let kind;
        match request.action {
            Action::SelectPlan => {
                record.suspended = false;
                self.current_plan_id = Some(record.manifest.plan_id.clone());
                kind = "planSelected";
            }
            action @ (Action::PublishSteps { .. }
            | Action::EditPlannedSteps { .. }
            | Action::BeginFinalization
            | Action::StartStep { .. }
            | Action::ReportStep { .. }
            | Action::Activity { .. }
            | Action::SkipStep { .. }
            | Action::Guide { .. }
            | Action::AcknowledgeGuidance { .. }) => {
                kind = crate::build_tracking::apply(
                    &mut record,
                    action,
                    now_epoch_ms(),
                    random_hex(24),
                )
                .map_err(Error::Message)?;
            }
            Action::Pause => {
                kind = "pauseRequested";
                record.progress.execution.pause_requested = true;
                record.progress.execution.paused = claim.is_none()
                    && record
                        .progress
                        .execution
                        .tracking
                        .finalization_token
                        .is_none();
                record.progress.execution.control_revision += 1;
            }
            Action::Resume => {
                record.suspended = false;
                if record.progress.execution.pause_requested && !record.progress.execution.paused {
                    return Err(Error::Message(
                        "wait for worker pause acknowledgment before resuming".into(),
                    ));
                }
                kind = "resumed";
                record.progress.execution.pause_requested = false;
                record.progress.execution.paused = false;
                record.progress.execution.control_revision += 1;
            }
            Action::SetEnabled {
                work_item_id,
                enabled,
            } => {
                kind = "taskEnabledChanged";
                if !record.progress.work_item_states.contains_key(&work_item_id)
                    || record.progress.work_item_states[&work_item_id]
                        == BuildWorkItemState::Complete
                {
                    return Err(Error::Message(
                        "only incomplete manifest tasks can be toggled".into(),
                    ));
                }
                record
                    .progress
                    .execution
                    .disabled_tasks
                    .retain(|id| id != &work_item_id);
                if !enabled {
                    record.progress.execution.disabled_tasks.push(work_item_id);
                }
                record.progress.execution.control_revision += 1;
            }
            Action::FinishMvp { work_item_id } => {
                kind = "finishMvpRequested";
                if claim
                    .as_ref()
                    .is_none_or(|claim| claim.work_item_id != work_item_id)
                {
                    return Err(Error::Message(
                        "MVP handoff requires the active task".into(),
                    ));
                }
                record.progress.execution.mvp_task = Some(work_item_id);
                record.progress.execution.control_revision += 1;
            }
            Action::EstablishBaseline {
                work_item_id,
                baseline,
            } => {
                kind = "baselineEstablished";
                let item = record
                    .manifest
                    .work_items
                    .iter()
                    .find(|item| item.work_item_id == work_item_id)
                    .ok_or_else(|| Error::Message("task not found".into()))?;
                if claim.as_ref().unwrap().work_item_id != work_item_id
                    || !item.baseline.behavior.is_empty()
                    || record
                        .progress
                        .execution
                        .legacy_baselines
                        .contains_key(&work_item_id)
                    || baseline.behavior.trim().is_empty()
                    || baseline.behavior.len() > 4096
                    || baseline.checks.is_empty()
                    || baseline.checks.len() > 32
                    || baseline
                        .checks
                        .iter()
                        .any(|s| s.trim().is_empty() || s.len() > 256)
                    || baseline.exclusions.len() > 32
                    || baseline.exclusions.iter().any(|s| s.len() > 1024)
                {
                    return Err(Error::Message("legacy baseline must be bounded, nonempty, and established once against the active task".into()));
                }
                record
                    .progress
                    .execution
                    .legacy_baselines
                    .insert(work_item_id, baseline);
            }
            Action::Heartbeat => {
                kind = "heartbeat";
            }
            Action::Checkpoint => {
                kind = "checkpoint";
                if claim.is_none() {
                    if record.progress.execution.pause_requested {
                        record.progress.execution.tracking.finalization_token = None;
                        record.progress.execution.paused = true;
                    }
                    record.progress.execution.acknowledged_revision =
                        record.progress.execution.control_revision;
                }
                let skipped = record
                    .progress
                    .execution
                    .tracking
                    .active_steps
                    .iter()
                    .chain(record.progress.execution.tracking.active_step.iter())
                    .any(|id| {
                        record
                            .progress
                            .execution
                            .tracking
                            .results
                            .get(id)
                            .is_some_and(|r| r.skip_requested)
                    });
                crate::build_tracking::checkpoint(&mut record);
                let id = claim
                    .as_ref()
                    .map(|c| c.work_item_id.clone())
                    .unwrap_or_default();
                let waiting_on_skips = crate::build_tracking::waiting_on_skips(&record, &id);
                if claim.is_some()
                    && (skipped
                        || waiting_on_skips
                        || record.progress.execution.pause_requested
                        || !record.task_enabled(&id)
                        || record.task_question_blocked(&id))
                {
                    record
                        .progress
                        .work_item_states
                        .insert(id.clone(), BuildWorkItemState::Pending);
                    record.progress.active_claim = None;
                    record.progress.state = BuildPlanState::Ready;
                    record.progress.execution.paused = record.progress.execution.pause_requested;
                }
                record.progress.execution.acknowledged_revision =
                    record.progress.execution.control_revision;
            }
            Action::Ask {
                work_item_id,
                entity_refs,
                text,
                blocking,
            } => {
                kind = "question";
                if claim.as_ref().unwrap().work_item_id != work_item_id
                    || text.trim().is_empty()
                    || text.len() > 4096
                    || entity_refs.is_empty()
                    || entity_refs.len() > 32
                    || record.progress.execution.questions.len() >= 128
                {
                    return Err(Error::Message(
                        "question must be bounded and linked to the active task".into(),
                    ));
                }
                let item = record
                    .manifest
                    .work_items
                    .iter()
                    .find(|item| item.work_item_id == work_item_id)
                    .unwrap();
                if entity_refs
                    .iter()
                    .any(|id| id != &item.entity_ref && !item.context_refs.contains(id))
                {
                    return Err(Error::Message(
                        "question targets must belong to the focused task context".into(),
                    ));
                }
                record
                    .progress
                    .execution
                    .questions
                    .push(crate::delivery_protocol::BuildQuestion {
                        id: format!("q-{}", record.progress.progress_revision + 1),
                        work_item_id: work_item_id.clone(),
                        entity_refs,
                        text,
                        blocking,
                        answer: None,
                        acknowledged: false,
                    });
                if blocking {
                    record
                        .progress
                        .work_item_states
                        .insert(work_item_id, BuildWorkItemState::Pending);
                    record.progress.active_claim = None;
                    record.progress.state = BuildPlanState::Ready;
                    record.progress.execution.paused = record.progress.execution.pause_requested;
                }
            }
            Action::Answer {
                question_id,
                answer,
            } => {
                kind = "answer";
                if answer.trim().is_empty() || answer.len() > 4096 {
                    return Err(Error::Message("answer must contain 1–4096 bytes".into()));
                }
                let question = record
                    .progress
                    .execution
                    .questions
                    .iter_mut()
                    .find(|q| q.id == question_id)
                    .ok_or_else(|| Error::Message("question not found".into()))?;
                if question.answer.is_some() {
                    return Err(Error::Message("question has already been answered".into()));
                }
                question.answer = Some(answer);
            }
            Action::AcknowledgeAnswer { question_id } => {
                kind = "answerAcknowledged";
                let question = record
                    .progress
                    .execution
                    .questions
                    .iter_mut()
                    .find(|q| q.id == question_id)
                    .ok_or_else(|| Error::Message("question not found".into()))?;
                if question.answer.is_none()
                    || claim.as_ref().unwrap().work_item_id != question.work_item_id
                {
                    return Err(Error::Message(
                        "claim this answered task before acknowledging".into(),
                    ));
                }
                question.acknowledged = true;
            }
        }
        if worker_action {
            record.progress.execution.last_contact_epoch_ms = Some(now_epoch_ms());
        }
        record.progress.progress_revision += 1;
        record.progress.updated_at_epoch_ms = now_epoch_ms();
        record
            .progress
            .execution
            .events
            .push(crate::delivery_protocol::BuildEvent {
                step_id: event_step,
                revision: record.progress.progress_revision,
                at_epoch_ms: now_epoch_ms(),
                kind: kind.into(),
                work_item_id: event_task,
            });
        if let Err(error) = self.persist_mutable_plan(&mut record) {
            self.current_plan_id = previous_focus;
            return Err(error);
        }
        self.builds
            .insert(record.manifest.plan_id.clone(), record.clone());
        Ok(record)
    }

    pub fn claim_next(&mut self, plan_id: &str, expected_revision: u64) -> Result<BuildPlanRecord> {
        let previous_focus = self.current_plan_id.clone();
        let mut record = self
            .builds
            .get(plan_id)
            .cloned()
            .ok_or_else(|| Error::Message("build plan not found".into()))?;
        if record.progress.progress_revision != expected_revision {
            return Err(Error::Message(
                "build plan progress revision conflict".into(),
            ));
        }
        record.execution_allowed().map_err(Error::Message)?;
        self.chat_execution_available(&record)?;
        if record.progress.active_claim.is_some() {
            return Err(Error::Message("a work item is already claimed".into()));
        }
        if record.progress.state.terminal() && record.progress.state != BuildPlanState::Failed {
            return Err(Error::Message("build plan is terminal".into()));
        }
        let completed = record
            .progress
            .work_item_states
            .iter()
            .filter_map(|(id, state)| {
                (*state == BuildWorkItemState::Complete).then_some(id.as_str())
            })
            .collect::<std::collections::BTreeSet<_>>();
        let item = record
            .manifest
            .work_items
            .iter()
            .filter(|item| {
                matches!(
                    record.progress.work_item_states.get(&item.work_item_id),
                    Some(BuildWorkItemState::Pending | BuildWorkItemState::Failed)
                ) && record.task_enabled(&item.work_item_id)
                    && !record.task_question_blocked(&item.work_item_id)
                    && !crate::build_tracking::waiting_on_skips(&record, &item.work_item_id)
                    && item
                        .depends_on
                        .iter()
                        .all(|dependency| completed.contains(dependency.as_str()))
            })
            .min_by_key(|item| (item.phase, item.work_item_id.clone()))
            .ok_or_else(|| Error::Message("no dependency-ready work item is available".into()))?;
        let claim = BuildClaim {
            work_item_id: item.work_item_id.clone(),
            claim_token: random_hex(24),
            claimed_at_epoch_ms: now_epoch_ms(),
        };
        record
            .progress
            .work_item_states
            .insert(item.work_item_id.clone(), BuildWorkItemState::Active);
        record.progress.execution.tracking.phase =
            Some(crate::delivery_protocol::BuildActivityPhase::Preparing);
        record
            .progress
            .execution
            .tracking
            .activity_updated_at_epoch_ms = Some(now_epoch_ms());
        record.progress.execution.tracking.activity =
            Some("Preparing implementation and verification tasks".into());
        record.progress.active_claim = Some(claim);
        self.current_plan_id = Some(plan_id.into());
        record.progress.state = BuildPlanState::Building;
        record.progress.execution.acknowledged_revision =
            record.progress.execution.control_revision;
        record.progress.execution.last_contact_epoch_ms = Some(now_epoch_ms());
        record.progress.progress_revision += 1;
        record.progress.diagnostic = None;
        record.progress.updated_at_epoch_ms = now_epoch_ms();
        if let Err(error) = self.persist_mutable_plan(&mut record) {
            self.current_plan_id = previous_focus;
            return Err(error);
        }
        self.builds.insert(plan_id.into(), record.clone());
        Ok(record)
    }

    pub fn update_permission(
        &mut self,
        update: crate::delivery_protocol::BuildPermissionUpdate,
    ) -> Result<BuildPlanRecord> {
        use crate::delivery_protocol::{
            BuildPermission, BuildPermissionDecision as Decision, ModificationPolicy,
        };
        let mut record = self.plan(&update.plan_id)?;
        if record.progress.progress_revision != update.expected_progress_revision {
            return Err(Error::Message(
                "build plan progress revision conflict".into(),
            ));
        }
        if matches!(
            record.progress.state,
            BuildPlanState::Complete | BuildPlanState::Stale
        ) {
            return Err(Error::Message("build plan is terminal".into()));
        }
        let item = record
            .manifest
            .work_items
            .iter()
            .find(|item| item.work_item_id == update.work_item_id)
            .ok_or_else(|| Error::Message("permission item is absent from manifest".into()))?;
        if item.modification_policy == ModificationPolicy::Block
            || update.proposed_changes.trim().is_empty()
            || update.proposed_changes.len() > 4096
            || update.affected_entity_refs.is_empty()
            || update.affected_entity_refs.len() > 100
            || update
                .user_response
                .as_ref()
                .is_some_and(|answer| answer.len() > 4096)
            || (item.modification_policy == ModificationPolicy::Ask
                && !update.affected_entity_refs.contains(&item.entity_ref))
        {
            return Err(Error::Message(
                "invalid or blocked permission request".into(),
            ));
        }
        for reference in &update.affected_entity_refs {
            if !record.manifest.work_items.iter().any(|target| {
                &target.entity_ref == reference
                    && target.modification_policy != ModificationPolicy::Block
            }) || record.manifest.excluded_refs.contains(reference)
            {
                return Err(Error::Message(
                    "permission cannot authorize locked or out-of-scope behavior".into(),
                ));
            }
        }
        let permission = if let Some(request_id) = &update.request_id {
            let prior = record
                .progress
                .permissions
                .get(&update.work_item_id)
                .ok_or_else(|| Error::Message("permission request not found".into()))?;
            if record.progress.work_item_states.get(&update.work_item_id)
                != Some(&BuildWorkItemState::WaitingPermission)
                || prior.decision == Decision::Approved
                || prior.request_id != *request_id
                || prior.project_id != record.manifest.project_id
                || prior.plan_id != record.manifest.plan_id
                || prior.scope_contract_revision != record.manifest.scope_contract_revision
                || prior.affected_entity_refs != update.affected_entity_refs
                || prior.proposed_changes != update.proposed_changes
                || update.decision == Decision::Pending
                || update
                    .user_response
                    .as_ref()
                    .is_none_or(|answer| answer.trim().is_empty())
            {
                return Err(Error::Message(
                    "permission decision must match the request and explicit user answer".into(),
                ));
            }
            BuildPermission {
                decision: update.decision,
                user_response: update.user_response,
                ..prior.clone()
            }
        } else {
            let claim = record.progress.active_claim.as_ref().ok_or_else(|| {
                Error::Message("claim an item before requesting permission".into())
            })?;
            if claim.work_item_id != update.work_item_id
                || update.claim_token.as_deref() != Some(claim.claim_token.as_str())
                || update.decision != Decision::Pending
                || update.user_response.is_some()
            {
                return Err(Error::Message(
                    "new permission requests require the active claim and a pending decision"
                        .into(),
                ));
            }
            BuildPermission {
                request_id: format!("permission-{}", random_hex(16)),
                project_id: record.manifest.project_id.clone(),
                plan_id: record.manifest.plan_id.clone(),
                work_item_id: update.work_item_id.clone(),
                scope_contract_revision: record.manifest.scope_contract_revision.clone(),
                affected_entity_refs: update.affected_entity_refs,
                proposed_changes: update.proposed_changes,
                decision: Decision::Pending,
                user_response: None,
            }
        };
        // Asking releases only this claim. Independent dependency-ready work can run.
        if record
            .progress
            .active_claim
            .as_ref()
            .is_some_and(|claim| claim.work_item_id == update.work_item_id)
        {
            record.progress.active_claim = None;
        }
        record.progress.work_item_states.insert(
            update.work_item_id.clone(),
            if permission.decision == Decision::Approved {
                BuildWorkItemState::Pending
            } else {
                BuildWorkItemState::WaitingPermission
            },
        );
        record
            .progress
            .permissions
            .insert(update.work_item_id, permission);
        record.progress.progress_revision += 1;
        record.progress.state = if record.progress.active_claim.is_some() {
            BuildPlanState::Building
        } else {
            BuildPlanState::Ready
        };
        record.progress.updated_at_epoch_ms = now_epoch_ms();
        validate_build_plan(&record, &self.project_id).map_err(Error::Message)?;
        self.persist_mutable_plan(&mut record)?;
        self.builds
            .insert(record.manifest.plan_id.clone(), record.clone());
        Ok(record)
    }

    pub fn record_result(
        &mut self,
        completion: crate::delivery_protocol::BuildPlanCompletion,
        success: bool,
    ) -> Result<BuildPlanRecord> {
        self.record_result_with_status(completion, success, None)
    }

    fn record_result_with_status(
        &mut self,
        completion: crate::delivery_protocol::BuildPlanCompletion,
        success: bool,
        transition: Option<(String, crate::delivery_protocol::BuildNodeStatusTransition)>,
    ) -> Result<BuildPlanRecord> {
        let mut record = self
            .builds
            .get(&completion.plan_id)
            .cloned()
            .ok_or_else(|| Error::Message("build plan not found".into()))?;
        record.execution_allowed().map_err(Error::Message)?;
        if record.progress.progress_revision != completion.expected_progress_revision {
            return Err(Error::Message(
                "build plan progress revision conflict".into(),
            ));
        }
        let claim = record
            .progress
            .active_claim
            .as_ref()
            .ok_or_else(|| Error::Message("build plan has no active claim".into()))?;
        if claim.claim_token != completion.claim_token
            || claim.work_item_id != completion.evidence.work_item_id
        {
            return Err(Error::Message("work-item claim token mismatch".into()));
        }
        if completion.evidence.physical_effects.iter().any(|effect| {
            let normalized = effect.to_ascii_lowercase();
            effect.len() > 2_048
                || normalized.contains("out-of-scope")
                || normalized.contains("unrelated feature")
                || normalized.contains("alternate flow")
                || normalized.contains("duplicate service")
                || normalized.contains("stub service")
        }) {
            return Err(Error::Message(
                "physical-effect evidence claims work outside the selected scope".into(),
            ));
        }
        let item = record
            .manifest
            .work_items
            .iter()
            .find(|item| item.work_item_id == claim.work_item_id)
            .ok_or_else(|| Error::Message("claimed work item is absent".into()))?;
        if !record.modification_authorized(item)
            && (success
                || !completion.evidence.changed_paths.is_empty()
                || !completion.evidence.physical_effects.is_empty())
        {
            return Err(Error::Message(
                "explicit permission is required before modifying this item".into(),
            ));
        }
        let baseline = record
            .progress
            .execution
            .legacy_baselines
            .get(&item.work_item_id)
            .unwrap_or(&item.baseline);
        if success
            && (baseline.behavior.is_empty()
                || baseline.checks.is_empty()
                || baseline.checks.iter().any(|name| {
                    completion
                        .evidence
                        .checks
                        .get(name)
                        .is_none_or(|value| value != "passed")
                }))
        {
            return Err(Error::Message(
                "required MVP baseline checks must all be recorded as passed".into(),
            ));
        }
        if success
            && record.progress.execution.questions.iter().any(|q| {
                q.work_item_id == item.work_item_id && q.answer.is_some() && !q.acknowledged
            })
        {
            return Err(Error::Message(
                "acknowledge the task's answers before completing".into(),
            ));
        }
        if success {
            crate::build_tracking::require_steps_complete(&record, Some(&item.work_item_id))
                .map_err(Error::Message)?;
        }
        let next = if success {
            BuildWorkItemState::Complete
        } else {
            BuildWorkItemState::Failed
        };
        record
            .progress
            .work_item_states
            .insert(claim.work_item_id.clone(), next);
        record.progress.active_claim = None;
        record.progress.progress_revision += 1;
        record.progress.state = if success {
            BuildPlanState::Ready
        } else {
            BuildPlanState::Failed
        };
        record.progress.diagnostic = completion.evidence.diagnostic.clone();
        record.progress.updated_at_epoch_ms = now_epoch_ms();
        record.evidence.evidence_revision += 1;
        record
            .evidence
            .changed_paths
            .extend(completion.evidence.changed_paths.iter().cloned());
        record.evidence.changed_paths.sort();
        record.evidence.changed_paths.dedup();
        record.evidence.items.insert(
            completion.evidence.work_item_id.clone(),
            completion.evidence,
        );
        if success && let Some((entity_ref, transition)) = transition {
            record
                .evidence
                .node_status_transitions
                .entry(entity_ref)
                .or_insert(transition);
        }
        validate_build_plan(&record, &self.project_id).map_err(Error::Message)?;
        self.persist_mutable_plan(&mut record)?;
        self.builds
            .insert(record.manifest.plan_id.clone(), record.clone());
        Ok(record)
    }

    pub fn complete_plan(
        &mut self,
        plan_id: &str,
        expected_revision: u64,
        graph_revision: String,
        checks: BTreeMap<String, String>,
    ) -> Result<BuildPlanRecord> {
        let mut record = self
            .builds
            .get(plan_id)
            .cloned()
            .ok_or_else(|| Error::Message("build plan not found".into()))?;
        record.execution_allowed().map_err(Error::Message)?;
        if record.progress.progress_revision != expected_revision
            || record.progress.active_claim.is_some()
            || record
                .progress
                .work_item_states
                .values()
                .any(|state| *state != BuildWorkItemState::Complete)
            || record.manifest.contract_outputs.iter().any(|output| {
                !record
                    .evidence
                    .generated_contracts
                    .contains(&output.document_path)
            })
        {
            return Err(Error::Message(
                "build plan cannot complete at this progress revision".into(),
            ));
        }
        if record
            .manifest
            .work_items
            .iter()
            .any(|item| !record.modification_authorized(item))
        {
            return Err(Error::Message(
                "build plan has unapproved or blocked modifications".into(),
            ));
        }
        crate::build_tracking::require_steps_complete(&record, None).map_err(Error::Message)?;
        if record.progress.execution.tracking.required
            && (checks.is_empty() || checks.values().any(|v| v != "passed"))
        {
            return Err(Error::Message(
                "integration checks must be recorded as passed".into(),
            ));
        }
        record.progress.execution.tracking.finalization_token = None;
        record.progress.progress_revision += 1;
        record.progress.state = BuildPlanState::Complete;
        record.progress.updated_at_epoch_ms = now_epoch_ms();
        record.evidence.evidence_revision += 1;
        record.evidence.checks = checks;
        record.evidence.completion_graph_revision = Some(graph_revision);
        self.persist_mutable_plan(&mut record)?;
        self.builds.insert(plan_id.into(), record.clone());
        self.prune()?;
        Ok(record)
    }

    pub fn record_contract_publication(
        &mut self,
        plan_id: &str,
        expected_progress_revision: u64,
        path: String,
        graph_revision: String,
    ) -> Result<BuildPlanRecord> {
        let mut record = self
            .builds
            .get(plan_id)
            .cloned()
            .ok_or_else(|| Error::Message("build plan not found".into()))?;
        record.execution_allowed().map_err(Error::Message)?;
        if record.progress.progress_revision != expected_progress_revision {
            return Err(Error::Message(
                "build plan progress revision conflict".into(),
            ));
        }
        record.progress.progress_revision += 1;
        record.evidence.evidence_revision += 1;
        record.evidence.generated_contracts.push(path);
        record.evidence.generated_contracts.sort();
        record.evidence.generated_contracts.dedup();
        record.evidence.completion_graph_revision = Some(graph_revision);
        self.persist_mutable_plan(&mut record)?;
        self.builds.insert(plan_id.into(), record.clone());
        Ok(record)
    }

    pub fn mark_plan_stale(&mut self, plan_id: &str, diagnostic: &str) -> Result<()> {
        let Some(mut record) = self.builds.get(plan_id).cloned() else {
            return Ok(());
        };
        if matches!(
            record.progress.state,
            BuildPlanState::Complete | BuildPlanState::Stale
        ) {
            return Ok(());
        }
        record.progress.state = BuildPlanState::Stale;
        record.progress.active_claim = None;
        record.progress.execution.tracking.finalization_token = None;
        record.progress.progress_revision += 1;
        record.progress.updated_at_epoch_ms = now_epoch_ms();
        record.progress.diagnostic = Some(diagnostic.into());
        self.persist_mutable_plan(&mut record)?;
        self.builds.insert(plan_id.into(), record);
        self.prune()?;
        Ok(())
    }

    pub fn submit(&mut self, record: ProposalRecord) -> Result<ProposalRecord> {
        validate_proposal(&record).map_err(Error::Message)?;
        if record.project_id != self.project_id || record.state != ProposalState::AwaitingReview {
            return Err(Error::Message(
                "proposal project or initial state is invalid".into(),
            ));
        }
        if self
            .proposals
            .values()
            .any(|proposal| !proposal.state.terminal())
        {
            return Err(Error::Message(
                "finish or cancel the current proposal before submitting another".into(),
            ));
        }
        for prior in self.proposals.keys().cloned().collect::<Vec<_>>() {
            let path = self.proposal_path(&prior);
            if path.exists() {
                fs::remove_file(path)?;
            }
        }
        self.proposals.clear();
        atomic_json(&self.proposal_path(&record.proposal_id), &record)?;
        self.proposals
            .insert(record.proposal_id.clone(), record.clone());
        Ok(record)
    }

    pub fn proposal(&self, id: &str) -> Option<ProposalRecord> {
        self.proposals.get(id).cloned()
    }

    pub fn proposals(&self) -> Vec<ProposalRecord> {
        self.proposals.values().cloned().collect()
    }

    pub fn transition(&mut self, decision: &ProposalDecision) -> Result<ProposalRecord> {
        let proposal = self
            .proposals
            .get_mut(&decision.proposal_id)
            .ok_or_else(|| Error::Message("proposal not found".into()))?;
        if decision.protocol_version != DAEMON_PROTOCOL_VERSION
            || proposal.state_revision != decision.expected_state_revision
        {
            return Err(Error::Message("proposal state revision conflict".into()));
        }
        let next = match (&proposal.state, &decision.kind) {
            (ProposalState::AwaitingReview, ProposalDecisionKind::Approve) => {
                ProposalState::Approved
            }
            (ProposalState::AwaitingReview, ProposalDecisionKind::Reject) => {
                ProposalState::Rejected
            }
            (ProposalState::AwaitingReview, ProposalDecisionKind::Cancel) => {
                ProposalState::Cancelled
            }
            (
                ProposalState::AwaitingReview | ProposalState::Approved,
                ProposalDecisionKind::Conflict,
            ) => ProposalState::Conflicted,
            (ProposalState::Approved, ProposalDecisionKind::Applied) => ProposalState::Applying,
            (ProposalState::Applying, ProposalDecisionKind::Applied) => ProposalState::Persisted,
            (ProposalState::Persisted, ProposalDecisionKind::Applied) => ProposalState::Publishing,
            (ProposalState::Publishing, ProposalDecisionKind::Applied) => ProposalState::Published,
            (
                ProposalState::Approved
                | ProposalState::Applying
                | ProposalState::Persisted
                | ProposalState::Publishing,
                ProposalDecisionKind::Failed,
            ) => ProposalState::Failed,
            (ProposalState::Published, ProposalDecisionKind::Reverted) => ProposalState::RolledBack,
            _ => return Err(Error::Message("illegal proposal state transition".into())),
        };
        proposal.state = next;
        proposal.state_revision += 1;
        proposal.diagnostic = decision.diagnostic.clone();
        proposal.updated_at_epoch_ms = now_epoch_ms();
        let record = proposal.clone();
        atomic_json(
            &self
                .root
                .join("proposals")
                .join(format!("{}.json", record.proposal_id)),
            &record,
        )?;
        Ok(record)
    }

    pub fn cancel(&mut self, id: &str, expected: u64) -> Result<ProposalRecord> {
        self.transition(&ProposalDecision {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            proposal_id: id.into(),
            expected_state_revision: expected,
            session_id: None,
            kind: ProposalDecisionKind::Cancel,
            diagnostic: None,
        })
    }

    pub fn attach_receipt(
        &mut self,
        id: &str,
        receipt: crate::delivery_protocol::PublicationReceipt,
    ) -> Result<ProposalRecord> {
        let proposal = self
            .proposals
            .get_mut(id)
            .ok_or_else(|| Error::Message("proposal not found".into()))?;
        if proposal.state != ProposalState::Published {
            return Err(Error::Message(
                "receipt requires a published proposal".into(),
            ));
        }
        proposal.receipt = Some(receipt);
        proposal.updated_at_epoch_ms = now_epoch_ms();
        let record = proposal.clone();
        atomic_json(&self.proposal_path(id), &record)?;
        Ok(record)
    }

    fn proposal_path(&self, id: &str) -> PathBuf {
        self.root.join("proposals").join(format!("{id}.json"))
    }

    fn prune(&mut self) -> Result<()> {
        let mut versions = self.build_versions.clone();
        for record in self.builds.values() {
            let head = versions
                .entry(record.manifest.scope_ref.clone())
                .or_insert_with(|| record.manifest.version.clone());
            if record.manifest.version.components() > head.components() {
                *head = record.manifest.version.clone();
            }
        }
        let mut candidate = self.builds.clone();
        let mut active_by_chat: BTreeMap<String, String> = BTreeMap::new();
        for r in candidate.values().filter(|r| !r.suspended) {
            let selected = active_by_chat
                .entry(r.chat.id.clone())
                .or_insert_with(|| r.manifest.plan_id.clone());
            let prior = &candidate[selected];
            if self.current_plan_id.as_ref() == Some(&r.manifest.plan_id)
                || (self.current_plan_id.as_ref() != Some(selected)
                    && (
                        r.manifest.created_at_epoch_ms,
                        r.manifest.version.components(),
                    ) > (
                        prior.manifest.created_at_epoch_ms,
                        prior.manifest.version.components(),
                    ))
            {
                *selected = r.manifest.plan_id.clone();
            }
        }
        for r in candidate.values_mut() {
            if matches!(
                r.progress.state,
                BuildPlanState::Complete | BuildPlanState::Stale
            ) || active_by_chat.get(&r.chat.id) != Some(&r.manifest.plan_id)
            {
                r.suspended = true;
            }
        }
        let current_plan_id = self
            .current_plan_id
            .clone()
            .filter(|id| candidate.contains_key(id));
        crate::workflow_graph::save_with_versions(
            &self.root.join("builds.grafeo"),
            &candidate,
            &versions,
            current_plan_id.as_deref(),
        )?;
        self.current_plan_id = current_plan_id;
        self.builds = candidate;
        self.build_versions = versions;
        // Remove migrated legacy plan files as well; a removed plan cannot return on restart.
        for entry in fs::read_dir(self.root.join("builds"))? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && !self
                    .builds
                    .contains_key(&entry.file_name().to_string_lossy().to_string())
            {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct EventState {
    next: u64,
    retained: VecDeque<RuntimeEvent>,
}

#[derive(Clone)]
pub struct ProjectRuntime {
    pub project: Arc<PathBuf>,
    pub project_id: Arc<String>,
    pub generation: Arc<String>,
    pub token: Arc<String>,
    pub app: AppState,
    pub graph: SchematicMcp,
    workflows: Arc<Mutex<WorkflowStore>>,
    live: Arc<Mutex<crate::live_sessions::Store>>,
    answer_publication_lock: Arc<Mutex<()>>,
    native_builders: Arc<Mutex<crate::native_builders::NativeBuilders>>,
    native_provider: Arc<OnceLock<Option<String>>>,
    session: Arc<RwLock<Option<BrowserSession>>>,
    lease: Arc<Mutex<Option<ApplicationLease>>>,
    events: Arc<Mutex<EventState>>,
    last_activity: Arc<AtomicU64>,
    mcp_connections: Arc<AtomicU64>,
    browser_base_url: Arc<OnceLock<String>>,
    browser_launcher: Arc<dyn BrowserLauncher>,
}

impl ProjectRuntime {
    pub fn load(project: impl AsRef<Path>, options: LoadOptions) -> Result<Self> {
        Self::load_with_browser_launcher(project, options, Arc::new(SystemBrowserLauncher))
    }

    pub fn load_with_browser_launcher(
        project: impl AsRef<Path>,
        options: LoadOptions,
        browser_launcher: Arc<dyn BrowserLauncher>,
    ) -> Result<Self> {
        let project = project.as_ref().canonicalize()?;
        let project_id = project_id(&project)?;
        crate::build_status::migrate_lifecycle(&project)?;
        let mut live = crate::live_sessions::Store::open(&project, &project_id)?;
        let graph = SchematicMcp::load(&project, options)?;
        let app = AppState::new(&project)?.with_graph(graph.clone());
        let workflows = WorkflowStore::open(&project)?;
        live.import_legacy(workflows.builds.values().cloned())?;
        Ok(Self {
            project: Arc::new(project),
            project_id: Arc::new(project_id),
            generation: Arc::new(random_hex(16)),
            token: Arc::new(random_hex(32)),
            app,
            graph,
            workflows: Arc::new(Mutex::new(workflows)),
            live: Arc::new(Mutex::new(live)),
            answer_publication_lock: Arc::new(Mutex::new(())),
            native_builders: Arc::new(
                Mutex::new(crate::native_builders::NativeBuilders::default()),
            ),
            native_provider: Arc::new(OnceLock::new()),
            session: Arc::new(RwLock::new(None)),
            lease: Arc::new(Mutex::new(None)),
            events: Arc::new(Mutex::new(EventState::default())),
            last_activity: Arc::new(AtomicU64::new(now_epoch_ms() as u64)),
            mcp_connections: Arc::new(AtomicU64::new(0)),
            browser_base_url: Arc::new(OnceLock::new()),
            browser_launcher,
        })
    }

    /// A layout read must not reconcile tasks or publish implementation statuses.
    pub(crate) async fn layout_state(&self) -> Result<crate::live_sessions::LiveState> {
        let (nodes, _) = self.graph.live_inventory().await;
        let mut state = self.live.lock().await.state.clone();
        state.nodes = nodes
            .into_iter()
            .map(|input| {
                let id = input.id.clone();
                let node = crate::live_sessions::Node {
                    status: input.status,
                    published_status: None,
                    generation: 0,
                    input,
                };
                (id, node)
            })
            .collect();
        Ok(state)
    }

    pub async fn live_state(&self) -> Result<crate::live_sessions::LiveState> {
        let (nodes, scopes) = self.graph.live_inventory().await;
        let mut store = self.live.lock().await;
        store.reconcile(nodes, &scopes)?;
        self.publish_live_statuses(&mut store).await?;
        Ok(store.state.clone())
    }

    pub async fn live_command(
        &self,
        command: crate::live_sessions::Command,
    ) -> Result<serde_json::Value> {
        if let crate::live_sessions::Command::Answer {
            session_id,
            question_id,
            answer,
        } = &command
        {
            return Box::pin(self.answer_and_publish(session_id, question_id, answer)).await;
        }
        let (nodes, scopes) = self.graph.live_inventory().await;
        let mut store = self.live.lock().await;
        store.reconcile(nodes.clone(), &scopes)?;
        let response = store.command(command)?;
        store.reconcile(nodes, &scopes)?;
        self.publish_live_statuses(&mut store).await?;
        Ok(response)
    }

    pub(crate) async fn sync_native_workers(&self) -> Result<()> {
        let provider = self
            .native_provider
            .get_or_init(|| crate::resolved_assistant_provider(self.project.as_path()));
        let mut manager = self.native_builders.lock().await;
        let mut store = self.live.lock().await;
        let updates = manager.sync(self.project.as_path(), provider.as_deref(), &mut store)?;
        store.transaction(|state|{for update in updates{if let Some(session)=state.sessions.get_mut(&update.session_id){session.native_process_count=update.running;session.launch_diagnostic=update.diagnostic;
            for task in session.tasks.values_mut(){
                for attempt in &mut task.attempts{if update.stopped_workers.contains(&attempt.worker_id){attempt.stop_acknowledged=true;}}
                if task.attempt.as_ref().is_some_and(|a|update.failed_workers.contains(&a.worker_id)){
                    if let Some(mut attempt)=task.attempt.take(){attempt.revoked=true;attempt.stop_acknowledged=true;task.attempts.push(attempt);}task.state=crate::live_sessions::TaskState::Blocked;task.blocker=Some("Native agent exited before finishing; update the task or restart execution after fixing the reported host problem".into());
                }
            }}}Ok(())})
    }

    pub async fn continuous_build_requested(&self) -> bool {
        self.live
            .lock()
            .await
            .state
            .sessions
            .values()
            .any(|session| {
                !session.paused && session.execution_request > 0 && session.has_active_goals()
            })
    }

    pub async fn stop_native_workers(&self) -> Result<()> {
        self.native_builders.lock().await.stop_all()
    }

    async fn publish_live_statuses(&self, store: &mut crate::live_sessions::Store) -> Result<()> {
        let mut changed = Vec::new();
        let _guard = self.app.document_write_lock.lock().await;
        let pending: Vec<_> = store
            .state
            .nodes
            .values()
            .filter(|n| n.status != n.input.status && n.published_status != Some(n.status))
            .cloned()
            .collect();
        let mut documents = std::collections::BTreeMap::new();
        for node in &pending {
            if self.has_dirty_path(&node.input.diagram).await {
                continue;
            }
            if !documents.contains_key(&node.input.diagram) {
                let path = self.app.resolve(&node.input.diagram, false)?;
                let xml = fs::read_to_string(&path)?;
                if format!("{:x}", Sha256::digest(xml.as_bytes()))
                    != node.input.diagram_revision.trim_start_matches("sha256:")
                {
                    continue;
                }
                documents.insert(node.input.diagram.clone(), (path, xml));
            }
            let (_, xml) = documents.get_mut(&node.input.diagram).unwrap();
            *xml = crate::build_status::advance_status(
                xml,
                &node.input.source_id,
                node.input.status.as_str(),
                node.status.as_str(),
            )?;
            changed.push((
                node.input.id.clone(),
                node.status,
                node.input.diagram.clone(),
            ));
        }
        for (_, (path, xml)) in documents {
            crate::atomic_write(&path, xml.as_bytes()).await?;
        }
        if !changed.is_empty() {
            store.transaction(|state| {
                for (id, status, _) in &changed {
                    if let Some(node) = state.nodes.get_mut(id) {
                        node.published_status = Some(*status);
                    }
                }
                Ok(())
            })?;
        }
        drop(_guard);
        let paths: std::collections::BTreeSet<_> =
            changed.into_iter().map(|(_, _, path)| path).collect();
        for path in paths {
            self.graph
                .notify_document_changed(&path, crate::schematic_mcp::DocumentChangeKind::Replaced)
                .await;
            self.emit("buildNodeStatusChanged", None, Some(path)).await;
        }
        Ok(())
    }

    pub fn set_browser_base_url(&self, value: String) -> Result<()> {
        let valid = value.starts_with("http://127.0.0.1:")
            || value.starts_with("http://localhost:")
            || value.starts_with("http://[::1]:");
        if !valid || value.contains('?') || value.contains('#') {
            return Err(Error::Message(
                "browser base URL must be a credential-free loopback HTTP origin".into(),
            ));
        }
        self.browser_base_url
            .set(value.trim_end_matches('/').to_string())
            .map_err(|_| Error::Message("browser base URL is already configured".into()))
    }

    fn authenticated_browser_url(&self) -> Result<String> {
        let base = self
            .browser_base_url
            .get()
            .ok_or_else(|| Error::Message("browser workspace is not ready".into()))?;
        Ok(format!(
            "{base}/?projectId={}&generation={}",
            self.project_id, self.generation
        ))
    }

    pub fn request_browser_open(&self) -> Result<()> {
        let target = self.authenticated_browser_url()?;
        self.browser_launcher.open(&target).map_err(Error::Message)
    }

    pub fn authenticate(
        &self,
        _legacy_token: &str,
        project_id: &str,
        generation: &str,
    ) -> Result<()> {
        // Optional identity guards prevent stale clients targeting another
        // project/generation; they are not authentication credentials.
        if (!project_id.is_empty() && project_id != self.project_id.as_str())
            || (!generation.is_empty() && generation != self.generation.as_str())
        {
            return Err(Error::Message(
                "daemon project or generation mismatch".into(),
            ));
        }
        self.touch();
        Ok(())
    }

    pub async fn register_session(&self, session: BrowserSession) -> Result<()> {
        validate_browser_session(&session).map_err(Error::Message)?;
        if session.daemon_generation != self.generation.as_str() {
            return Err(Error::Message(
                "browser session belongs to a stale daemon generation".into(),
            ));
        }
        *self.session.write().await = Some(session);
        self.touch();
        Ok(())
    }

    pub async fn expire_sessions(&self, now: u128) -> usize {
        let mut session = self.session.write().await;
        if session.as_ref().is_some_and(|session| {
            now.saturating_sub(session.heartbeat_epoch_ms) > SESSION_TIMEOUT_MS
        }) {
            *session = None;
            1
        } else {
            0
        }
    }

    async fn workspace_snapshot(
        &self,
        timeout: std::time::Duration,
    ) -> Result<RuntimeWorkspaceSnapshot> {
        self.expire_sessions(now_epoch_ms()).await;
        if let Some(session) = self.session.read().await.clone() {
            return self
                .finish_workspace_snapshot(
                    WorkspaceLaunchState::AlreadyConnected,
                    Some(session),
                    None,
                )
                .await;
        }

        if self.browser_base_url.get().is_none() {
            return self
                .finish_workspace_snapshot(
                    WorkspaceLaunchState::Failed,
                    None,
                    Some("The browser workspace is not ready. Retry, then run ./ssw (macOS) or ssw.cmd (Windows) if needed.".into()),
                )
                .await;
        }
        if self.request_browser_open().is_err() {
            return self
                .finish_workspace_snapshot(
                    WorkspaceLaunchState::Failed,
                    None,
                    Some("The system browser could not be opened. Run ./ssw (macOS) or ssw.cmd (Windows) in this project.".into()),
                )
                .await;
        }

        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if let Some(session) = self.session.read().await.clone() {
                return self
                    .finish_workspace_snapshot(
                        WorkspaceLaunchState::OpenedAndConnected,
                        Some(session),
                        None,
                    )
                    .await;
            }
            if tokio::time::Instant::now() >= deadline {
                return self
                    .finish_workspace_snapshot(
                        WorkspaceLaunchState::OpenRequested,
                        None,
                        Some("The browser was asked to open. If it does not appear, run ./ssw (macOS) or ssw.cmd (Windows) in this project.".into()),
                    )
                    .await;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }

    async fn finish_workspace_snapshot(
        &self,
        launch_state: WorkspaceLaunchState,
        session: Option<BrowserSession>,
        diagnostic: Option<String>,
    ) -> Result<RuntimeWorkspaceSnapshot> {
        let mut workflows = self.workflows.lock().await;
        self.reconcile_pending_proposals(&mut workflows)?;
        let snapshot = RuntimeWorkspaceSnapshot {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            project_id: self.project_id.to_string(),
            launch_state,
            active_diagram: session
                .as_ref()
                .and_then(|value| value.active_diagram.clone()),
            selected_entity_refs: session
                .map(|value| value.selected_entity_refs)
                .unwrap_or_default(),
            interview: workflows.current_interview(),
            proposal: workflows.current_proposal_summary(),
            diagnostic,
        };
        validate_runtime_workspace(&snapshot).map_err(Error::Message)?;
        self.touch();
        Ok(snapshot)
    }

    pub async fn open_design_workspace(&self) -> Result<RuntimeWorkspaceSnapshot> {
        self.workspace_snapshot(WORKSPACE_READY_TIMEOUT).await
    }

    pub async fn has_dirty_path(&self, path: &str) -> bool {
        self.session
            .read()
            .await
            .as_ref()
            .is_some_and(|session| session.dirty_documents.iter().any(|value| value == path))
    }

    pub async fn emit(
        &self,
        kind: &str,
        proposal: Option<&ProposalRecord>,
        message: Option<String>,
    ) -> RuntimeEvent {
        let mut state = self.events.lock().await;
        state.next += 1;
        let event = RuntimeEvent {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            event_id: state.next,
            daemon_generation: self.generation.to_string(),
            kind: kind.into(),
            proposal_id: proposal.map(|value| value.proposal_id.clone()),
            state_revision: proposal.map(|value| value.state_revision),
            diagram_path: proposal.map(|value| value.diagram_path.clone()),
            message,
        };
        state.retained.push_back(event.clone());
        while state.retained.len() > MAX_EVENTS {
            state.retained.pop_front();
        }
        self.touch();
        event
    }

    pub async fn events_after(&self, event_id: u64) -> Vec<RuntimeEvent> {
        self.events
            .lock()
            .await
            .retained
            .iter()
            .filter(|event| event.event_id > event_id)
            .cloned()
            .collect()
    }

    fn validate_proposal_against_saved_diagrams(&self, proposal: &ProposalRecord) -> Result<()> {
        if proposal.operation_registry_version != crate::assistant::SCHEMA_VERSION {
            return Err(Error::Message(
                "unsupported diagram operation registry version".into(),
            ));
        }
        if !proposal
            .source_revisions
            .contains_key(&proposal.diagram_path)
        {
            return Err(Error::Message(
                "proposal must bind its target diagram revision".into(),
            ));
        }
        if proposal.operations.is_empty() {
            return Err(Error::Message(
                "proposal must contain at least one edit operation".into(),
            ));
        }
        let diagram_kind = if proposal.diagram_path.ends_with(".cmmn") {
            "cmmn"
        } else if proposal.diagram_path.ends_with(".bpmn") {
            "bpmn"
        } else {
            return Err(Error::Message(
                "proposal target must be a BPMN or CMMN diagram".into(),
            ));
        };
        let mut elements = Vec::new();
        for path in proposal.source_revisions.keys() {
            let confined = self.app.resolve(path, false)?;
            let bytes = fs::read(&confined)?;
            let authored = if path.ends_with(".md") {
                crate::embedding_document::parse_markdown(
                    std::str::from_utf8(&bytes)
                        .map_err(|_| Error::Message("proposal Markdown must be UTF-8".into()))?,
                )
                .body
                .into_bytes()
            } else {
                bytes
            };
            let current = format!("sha256:{:x}", Sha256::digest(&authored));
            if proposal.source_revisions.get(path) != Some(&current) {
                return Err(Error::Message(format!(
                    "proposal source revision is stale for {path}"
                )));
            }
            if path.ends_with(".bpmn") || path.ends_with(".cmmn") {
                let xml = std::str::from_utf8(&authored).map_err(|_| {
                    Error::Message(format!("proposal diagram must be UTF-8: {path}"))
                })?;
                elements.extend(crate::schematic_graph::proposal_elements(
                    xml,
                    Path::new(path),
                )?);
            }
        }
        let revision = &proposal.source_revisions[&proposal.diagram_path];
        let plan = crate::assistant::AssistantPlan {
            version: proposal.operation_registry_version.clone(),
            request_id: proposal.proposal_id.clone(),
            source_revision: revision.clone(),
            summary: proposal.summary.clone(),
            assumptions: proposal.assumptions.clone(),
            warnings: proposal.warnings.clone(),
            operations: proposal.operations.clone(),
        };
        let request = crate::assistant::AssistantRequest {
            request_id: proposal.proposal_id.clone(),
            prompt: String::new(),
            snapshot: serde_json::json!({
                "diagramPath": proposal.diagram_path,
                "diagramKind": diagram_kind,
                "scope": "diagram",
                "sourceRevision": revision,
                "graph": {"nodes": elements, "flows": []},
            }),
            turns: vec![],
        };
        crate::assistant::validate_submitted_operations(&plan, &request)
    }

    fn reconcile_pending_proposals(&self, store: &mut WorkflowStore) -> Result<()> {
        for proposal in store.proposals() {
            if proposal.state != ProposalState::AwaitingReview {
                continue;
            }
            if let Err(error) = self.validate_proposal_against_saved_diagrams(&proposal) {
                store.transition(&ProposalDecision {
                    protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                    proposal_id: proposal.proposal_id,
                    expected_state_revision: proposal.state_revision,
                    session_id: None,
                    kind: ProposalDecisionKind::Conflict,
                    diagnostic: Some(format!(
                        "{error}. Reload the saved diagram and submit a replacement proposal."
                    )),
                })?;
            }
        }
        Ok(())
    }

    async fn require_clean_proposal_sources(&self, proposal: &ProposalRecord) -> Result<()> {
        for path in proposal.source_revisions.keys() {
            if self.has_dirty_path(path).await {
                return Err(Error::Message(format!(
                    "proposal target is dirty in a browser session: {path}"
                )));
            }
        }
        Ok(())
    }

    pub async fn submit_proposal(&self, proposal: ProposalRecord) -> Result<ProposalRecord> {
        self.require_clean_proposal_sources(&proposal).await?;
        let mut workflows = self.workflows.lock().await;
        self.reconcile_pending_proposals(&mut workflows)?;
        self.validate_proposal_against_saved_diagrams(&proposal)?;
        let proposal = workflows.submit(proposal)?;
        drop(workflows);
        self.emit("proposalSubmitted", Some(&proposal), None).await;
        Ok(proposal)
    }

    pub async fn proposal(&self, id: &str) -> Result<Option<ProposalRecord>> {
        let mut workflows = self.workflows.lock().await;
        self.reconcile_pending_proposals(&mut workflows)?;
        Ok(workflows.proposal(id))
    }
    pub async fn save_interview(&self, record: InterviewRecord) -> Result<InterviewRecord> {
        self.workflows.lock().await.save_interview(record.clone())?;
        self.emit("interviewUpdated", None, Some(record.interview_id.clone()))
            .await;
        Ok(record)
    }
    pub async fn proposals(&self) -> Result<Vec<ProposalRecord>> {
        let mut workflows = self.workflows.lock().await;
        self.reconcile_pending_proposals(&mut workflows)?;
        Ok(workflows.proposals())
    }

    pub async fn decide(&self, decision: ProposalDecision) -> Result<ProposalRecord> {
        if matches!(decision.kind, ProposalDecisionKind::Approve) && decision.session_id.is_none() {
            return Err(Error::Message(
                "only a browser session may approve a proposal".into(),
            ));
        }
        if let Some(session) = &decision.session_id
            && self
                .session
                .read()
                .await
                .as_ref()
                .map(|active| &active.session_id)
                != Some(session)
        {
            return Err(Error::Message(
                "proposal decision browser session is not active".into(),
            ));
        }
        if matches!(
            decision.kind,
            ProposalDecisionKind::Applied
                | ProposalDecisionKind::Failed
                | ProposalDecisionKind::Reverted
        ) {
            let lease_guard = self.lease.lock().await;
            let lease = lease_guard
                .as_ref()
                .filter(|lease| lease.proposal_id == decision.proposal_id)
                .ok_or_else(|| {
                    Error::Message("proposal has no active browser application lease".into())
                })?;
            if decision.session_id.as_deref() != Some(&lease.session_id)
                || lease.daemon_generation != self.generation.as_str()
                || lease.expires_at_epoch_ms < now_epoch_ms()
            {
                return Err(Error::Message(
                    "proposal application lease is stale or belongs to another browser".into(),
                ));
            }
        }
        if decision.kind == ProposalDecisionKind::Approve
            && let Some(proposal) = self.proposal(&decision.proposal_id).await?
        {
            self.require_clean_proposal_sources(&proposal).await?;
        }
        let mut workflows = self.workflows.lock().await;
        if decision.kind == ProposalDecisionKind::Approve {
            self.reconcile_pending_proposals(&mut workflows)?;
            if let Some(proposal) = workflows.proposal(&decision.proposal_id)
                && proposal.state == ProposalState::Conflicted
            {
                return Err(Error::Message(
                    proposal
                        .diagnostic
                        .unwrap_or_else(|| "proposal is stale".into()),
                ));
            }
        }
        let mut proposal = workflows.transition(&decision)?;
        drop(workflows);
        if matches!(decision.kind, ProposalDecisionKind::Approve) {
            *self.lease.lock().await = Some(ApplicationLease {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                proposal_id: proposal.proposal_id.clone(),
                session_id: decision
                    .session_id
                    .clone()
                    .expect("approval session validated"),
                daemon_generation: self.generation.to_string(),
                proposal_revision: proposal.state_revision,
                expires_at_epoch_ms: now_epoch_ms() + 60_000,
            });
        } else if proposal.state.terminal() {
            *self.lease.lock().await = None;
        }
        if proposal.state == ProposalState::Published
            && let Some(receipt) = self.graph.refresh_status_public().await.receipt
        {
            proposal = self
                .workflows
                .lock()
                .await
                .attach_receipt(&proposal.proposal_id, receipt)?;
        }
        self.emit(
            "proposalStateChanged",
            Some(&proposal),
            proposal.diagnostic.clone(),
        )
        .await;
        Ok(proposal)
    }

    pub async fn cancel_proposal(&self, id: &str, expected: u64) -> Result<ProposalRecord> {
        let proposal = self.workflows.lock().await.cancel(id, expected)?;
        self.emit("proposalStateChanged", Some(&proposal), None)
            .await;
        Ok(proposal)
    }

    pub async fn create_build_plan(
        &self,
        request: CreateBuildPlanRequest,
    ) -> Result<BuildPlanRecord> {
        if request.protocol_version != BUILD_PLAN_PROTOCOL_VERSION
            || request.project_id != self.project_id.as_str()
        {
            return Err(Error::Message(
                "build-plan request belongs to another project or protocol".into(),
            ));
        }
        if self
            .session
            .read()
            .await
            .as_ref()
            .is_some_and(|session| !session.dirty_documents.is_empty())
        {
            return Err(Error::Message(
                "save every open diagram and document before creating a build plan".into(),
            ));
        }
        let summary = self.graph.summary().await;
        if summary.revision != request.expected_graph_revision
            || summary.source_manifest_revision != request.expected_source_manifest_revision
        {
            return Err(Error::Message(
                "published graph or source manifest changed; resolve scope again".into(),
            ));
        }
        let root = self
            .graph
            .resolve_plan_selection(
                &request.diagram_path,
                request.selected_entity_ref.as_deref(),
            )
            .await?;
        self.create_build_plan_for_scope(request, root.id).await
    }

    pub async fn create_build_plan_for_scope(
        &self,
        request: CreateBuildPlanRequest,
        scope_ref: String,
    ) -> Result<BuildPlanRecord> {
        if self
            .session
            .read()
            .await
            .as_ref()
            .is_some_and(|session| !session.dirty_documents.is_empty())
        {
            return Err(Error::Message(
                "save every open diagram and document before creating a build plan".into(),
            ));
        }
        let summary = self.graph.summary().await;
        if request.protocol_version != BUILD_PLAN_PROTOCOL_VERSION
            || request.project_id != self.project_id.as_str()
            || summary.revision != request.expected_graph_revision
            || summary.source_manifest_revision != request.expected_source_manifest_revision
        {
            return Err(Error::Message(
                "build-plan authority is stale or belongs to another project".into(),
            ));
        }
        let envelope = self.graph.plan_scope(&scope_ref).await?;
        let mut workflows = self.workflows.lock().await;
        let version = match workflows.version_decision_for_chat(
            &scope_ref,
            &envelope.scope_contract_revision,
            request.semantic_bump,
            request.expected_prior_version.as_ref(),
            &request.chat.id,
        )? {
            // Looking up an unchanged plan must never activate paused work.
            VersionDecision::Resume(record) => return Ok(*record),
            VersionDecision::Create(version) => version,
        };
        let plan_id = format!("plan-{}", random_hex(12));
        let work_items = build_work_items(&envelope);
        // Publish the scheduling controls in the same durable save as the plan.
        // Until tasks are selected and explicitly resumed, no claim is allowed.
        let execution = crate::delivery_protocol::BuildExecution {
            pause_requested: true,
            paused: true,
            disabled_tasks: work_items
                .iter()
                .map(|item| item.work_item_id.clone())
                .collect(),
            ..Default::default()
        };
        let task_groups = build_task_groups(&envelope, &work_items);
        let work_item_states = work_items
            .iter()
            .map(|item| (item.work_item_id.clone(), BuildWorkItemState::Pending))
            .collect();
        let now = now_epoch_ms();
        let record = BuildPlanRecord {
            chat: request.chat,
            suspended: false,
            suspended_source_revision: None,
            suspension_source_inventory: None,
            task_labels: BTreeMap::new(),
            manifest: BuildPlanManifest {
                task_groups,
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: plan_id.clone(),
                project_id: self.project_id.to_string(),
                scope_ref: envelope.root.id.clone(),
                scope_label: if envelope.root.label.trim().is_empty() {
                    envelope.root.owner_name.clone()
                } else {
                    envelope.root.label.clone()
                },
                version,
                scope_contract_revision: envelope.scope_contract_revision,
                source_manifest_revision: envelope.source_manifest_revision,
                graph_revision: envelope.revision,
                diagram_path: request.diagram_path.clone(),
                selected_entity_ref: request.selected_entity_ref.clone(),
                work_items,
                context_refs: envelope
                    .context_only
                    .iter()
                    .map(|entity| entity.id.clone())
                    .collect(),
                excluded_refs: envelope
                    .excluded
                    .iter()
                    .map(|entity| entity.id.clone())
                    .collect(),
                contract_outputs: envelope.contract_outputs,
                created_at_epoch_ms: now,
            },
            progress: BuildPlanProgress {
                execution,
                permissions: BTreeMap::new(),
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: plan_id.clone(),
                progress_revision: 1,
                state: BuildPlanState::Ready,
                work_item_states,
                active_claim: None,
                diagnostic: None,
                updated_at_epoch_ms: now,
            },
            evidence: BuildPlanEvidence {
                node_status_transitions: BTreeMap::new(),
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: plan_id.clone(),
                evidence_revision: 1,
                items: BTreeMap::new(),
                changed_paths: vec![],
                checks: BTreeMap::new(),
                generated_contracts: vec![],
                completion_graph_revision: None,
            },
        };
        let record = workflows.save_plan(record)?;
        let source_revision = summary.source_manifest_revision.clone();
        let legacy = BuildRequest {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            request_id: record.manifest.plan_id.clone(),
            project_id: self.project_id.to_string(),
            diagram_path: record.manifest.diagram_path.clone(),
            source_revision,
            graph_revision: record.manifest.graph_revision.clone(),
            selected_entity_ref: record.manifest.selected_entity_ref.clone(),
            request_revision: record.progress.progress_revision,
            state: BuildState::Ready,
            changed_paths: vec![],
            checks: BTreeMap::new(),
            diagnostic: Some(format!(
                "{} version {}",
                record.manifest.scope_label, record.manifest.version
            )),
            updated_at_epoch_ms: now,
        };
        workflows.save_build(legacy)?;
        drop(workflows);
        self.emit(
            "buildPlanReady",
            None,
            Some(record.manifest.plan_id.clone()),
        )
        .await;
        Ok(record)
    }

    pub async fn build_plans(&self) -> Vec<BuildPlanSummary> {
        let records: Vec<_> = self
            .workflows
            .lock()
            .await
            .builds
            .values()
            .cloned()
            .collect();
        for record in records.into_iter().filter(|r| {
            !matches!(
                r.progress.state,
                BuildPlanState::Complete | BuildPlanState::Stale
            )
        }) {
            let _ = self.validate_plan_scope_authority(&record, "list").await;
        }
        self.workflows.lock().await.plans()
    }

    pub async fn build_plan(&self, selector: &str) -> Result<BuildPlanRecord> {
        let record = self.workflows.lock().await.plan(selector)?;
        if record.progress.state != BuildPlanState::Stale
            && record
                .evidence
                .node_status_transitions
                .values()
                .any(|t| !t.applied)
        {
            self.validate_plan_scope_authority(&record, "status publication")
                .await?;
        }
        self.workflows.lock().await.plan(selector)
    }

    async fn validate_plan_scope_authority(
        &self,
        record: &BuildPlanRecord,
        action: &str,
    ) -> Result<crate::schematic_graph::PlanScopeEnvelope> {
        let current_scope = self.graph.plan_scope_with_completion(record).await;
        if let Ok(scope) = &current_scope
            && scope.scope_contract_revision == record.manifest.scope_contract_revision
        {
            self.sync_completed_node_statuses(record).await?;
            return current_scope;
        }
        self.workflows
            .lock()
            .await
            .mark_plan_stale(&record.manifest.plan_id, "selected build scope changed")?;
        Err(Error::Message(format!(
            "selected build scope changed; {action} authority is stale"
        )))
    }

    pub async fn claim_next_build_item(
        &self,
        plan_id: &str,
        expected_revision: u64,
    ) -> Result<BuildPlanRecord> {
        let record = self.workflows.lock().await.plan(plan_id)?;
        self.validate_plan_scope_authority(&record, "claim").await?;
        self.workflows
            .lock()
            .await
            .claim_next(plan_id, expected_revision)
    }

    pub async fn update_build_permission(
        &self,
        update: crate::delivery_protocol::BuildPermissionUpdate,
    ) -> Result<BuildPlanRecord> {
        let record = self.workflows.lock().await.plan(&update.plan_id)?;
        self.validate_plan_scope_authority(&record, "permission")
            .await?;
        self.workflows.lock().await.update_permission(update)
    }

    pub async fn control_build_plan(
        &self,
        request: crate::delivery_protocol::BuildControlRequest,
    ) -> Result<BuildPlanRecord> {
        let record = self.build_plan(&request.plan_id).await?;
        self.validate_plan_scope_authority(&record, "control")
            .await?;
        self.workflows.lock().await.control_plan(request)
    }

    pub async fn build_item_context(&self, plan_id: &str) -> Result<BuildWorkItemContext> {
        let record = self.workflows.lock().await.plan(plan_id)?;
        let claim = record.progress.active_claim.clone().ok_or_else(|| {
            Error::Message("claim the next work item before loading context".into())
        })?;
        let focused_item = record
            .manifest
            .work_items
            .iter()
            .find(|item| item.work_item_id == claim.work_item_id)
            .cloned()
            .ok_or_else(|| Error::Message("claimed work item is absent from manifest".into()))?;
        let current_scope = self
            .validate_plan_scope_authority(&record, "context")
            .await?;
        // Older manifests derive the same view without rewriting their immutable plan.
        let groups = if record.manifest.task_groups.is_empty() {
            build_task_groups(&current_scope, &record.manifest.work_items)
        } else {
            record.manifest.task_groups.clone()
        };
        let task_group = groups
            .into_iter()
            .find(|group| group.work_item_ids.contains(&claim.work_item_id));
        let mut all_refs = task_group
            .as_ref()
            .map(|group| group.context_refs.iter().cloned().collect())
            .unwrap_or_else(std::collections::BTreeSet::new);
        all_refs.insert(focused_item.entity_ref.clone());
        // Dependencies are explicit cross-group context, not the entire project.
        all_refs.extend(
            record
                .manifest
                .work_items
                .iter()
                .filter(|item| focused_item.depends_on.contains(&item.work_item_id))
                .map(|item| item.entity_ref.clone()),
        );
        let group_ids = task_group
            .as_ref()
            .map(|group| group.work_item_ids.clone())
            .unwrap_or_default();
        let (entities, relationships, citations) = self.graph.plan_context(&all_refs).await;
        let mut focused_item = focused_item;
        if let Some(entity) = entities
            .iter()
            .find(|e| e.id == focused_item.entity_ref)
            .filter(|_| focused_item.element_type != "integration-verification")
        {
            focused_item.label = readable_work_label(entity, &entities, &relationships);
        }

        let (semantic_entities, vector_ready, retrieval_mode) = self
            .graph
            .build_semantic_context(&focused_item.entity_ref, &current_scope.revision, &all_refs)
            .await?;
        Ok(BuildWorkItemContext {
            task_group,
            semantic_context: semantic_entities
                .into_iter()
                .map(|entity| BuildContextEntity {
                    entity_ref: entity.id,
                    label: entity.label,
                    element_type: entity.element_type,
                    implementation_status: entity
                        .implementation_status
                        .map(|status| status.as_str().into()),
                    logical_markdown: entity.markdown,
                    implementation_contract_markdown: entity.implementation_contract_markdown,
                })
                .collect(),
            vector_ready,
            retrieval_mode,
            modification_authorized: record.modification_authorized(&focused_item),
            permission: record
                .progress
                .permissions
                .get(&focused_item.work_item_id)
                .cloned(),
            plan_id: record.manifest.plan_id,
            version: record.manifest.version,
            progress_revision: record.progress.progress_revision,
            claim,
            focused_item: focused_item.clone(),
            supporting_items: record
                .manifest
                .work_items
                .into_iter()
                .filter(|item| {
                    item.work_item_id != focused_item.work_item_id
                        && group_ids.contains(&item.work_item_id)
                })
                .collect(),
            context_refs: all_refs.iter().cloned().collect(),
            excluded_refs: record
                .manifest
                .excluded_refs
                .into_iter()
                .filter(|id| all_refs.contains(id))
                .collect(),
            completed_evidence: record
                .evidence
                .items
                .into_values()
                .filter(|item| {
                    group_ids.contains(&item.work_item_id)
                        || focused_item.depends_on.contains(&item.work_item_id)
                })
                .collect(),
            entities: entities
                .into_iter()
                .map(|entity| BuildContextEntity {
                    entity_ref: entity.id,
                    label: entity.label,
                    element_type: entity.element_type,
                    implementation_status: entity
                        .implementation_status
                        .map(|status| status.as_str().into()),
                    logical_markdown: entity.markdown,
                    implementation_contract_markdown: entity.implementation_contract_markdown,
                })
                .collect(),
            relationships: relationships
                .into_iter()
                .map(|relation| BuildContextRelation {
                    relation_type: relation.relation_type,
                    source: relation.source,
                    target: relation.target,
                })
                .collect(),
            citations: citations
                .into_iter()
                .map(|(id, citation)| {
                    (
                        id,
                        BuildContextCitation {
                            diagram: citation.diagram,
                            document: citation.document,
                            source_id: citation.source_id,
                        },
                    )
                })
                .collect(),
            graph_revision: current_scope.revision,
        })
    }

    async fn sync_completed_node_statuses(&self, record: &BuildPlanRecord) -> Result<()> {
        for (entity_ref, transition) in &record.evidence.node_status_transitions {
            if transition.applied || self.has_dirty_path(&transition.diagram).await {
                continue;
            }
            let hash = self
                .graph
                .completion_source_revision(record, &transition.diagram)
                .await?;
            if !self.app.advance_completed_node(transition, &hash).await? {
                continue;
            }
            let mut store = self.workflows.lock().await;
            let mut current = store.plan(&record.manifest.plan_id)?;
            let Some(saved) = current.evidence.node_status_transitions.get_mut(entity_ref) else {
                continue;
            };
            if saved.applied {
                continue;
            }
            saved.applied = true;
            current.evidence.evidence_revision += 1;
            store.persist_mutable_plan(&mut current)?;
            store
                .builds
                .insert(current.manifest.plan_id.clone(), current);
            drop(store);
            self.emit(
                "buildNodeStatusChanged",
                None,
                Some(transition.diagram.clone()),
            )
            .await;
        }
        Ok(())
    }

    pub async fn record_build_item(
        &self,
        completion: crate::delivery_protocol::BuildPlanCompletion,
        success: bool,
    ) -> Result<BuildPlanRecord> {
        let record = self.workflows.lock().await.plan(&completion.plan_id)?;
        self.validate_plan_scope_authority(&record, "result")
            .await?;
        let item = record
            .manifest
            .work_items
            .iter()
            .find(|i| i.work_item_id == completion.evidence.work_item_id);
        let mut transition = None;
        if success
            && let Some(item) = item
            && item.element_type != "integration-verification"
            && !record
                .evidence
                .node_status_transitions
                .contains_key(&item.entity_ref)
        {
            let refs = std::collections::BTreeSet::from([item.entity_ref.clone()]);
            let (entities, _, citations) = self.graph.plan_context(&refs).await;
            if let Some(entity) = entities.first()
                && entity.kind == crate::schematic_graph::EntityKind::DiagramNode
                && let Some(status) = entity.implementation_status
                && let Some(to) = match status {
                    crate::schematic_graph::ImplementationStatus::New => Some("modify"),
                    crate::schematic_graph::ImplementationStatus::Modify => Some("locked"),
                    _ => None,
                }
                && let Some(citation) = citations.get(&item.entity_ref)
                && let Some(source_id) = &citation.source_id
            {
                transition = Some((
                    item.entity_ref.clone(),
                    crate::delivery_protocol::BuildNodeStatusTransition {
                        from: status.as_str().into(),
                        to: to.into(),
                        diagram: citation.diagram.clone(),
                        source_id: source_id.clone(),
                        applied: false,
                    },
                ));
            }
        }
        let record = self
            .workflows
            .lock()
            .await
            .record_result_with_status(completion, success, transition)?;
        self.sync_completed_node_statuses(&record).await?;
        self.workflows.lock().await.plan(&record.manifest.plan_id)
    }

    pub async fn publish_generated_contract(
        &self,
        submission: GeneratedContractSubmission,
    ) -> Result<crate::delivery_protocol::DocumentRevision> {
        validate_generated_contract_submission(&submission).map_err(Error::Message)?;
        let record = self.workflows.lock().await.plan(&submission.plan_id)?;
        if record.progress.progress_revision != submission.expected_progress_revision {
            return Err(Error::Message(
                "build plan progress revision conflict".into(),
            ));
        }
        record.execution_allowed().map_err(Error::Message)?;
        let claim = record
            .progress
            .active_claim
            .as_ref()
            .ok_or_else(|| Error::Message("build plan has no active work-item claim".into()))?;
        if claim.claim_token != submission.claim_token {
            return Err(Error::Message("work-item claim token mismatch".into()));
        }
        let item = record
            .manifest
            .work_items
            .iter()
            .find(|item| item.work_item_id == claim.work_item_id)
            .ok_or_else(|| Error::Message("claimed work item is absent from manifest".into()))?;
        if !item.generated_contract || item.entity_ref != submission.entity_ref {
            return Err(Error::Message(
                "the active claim does not authorize an edge/event contract".into(),
            ));
        }
        if !record.modification_authorized(item) {
            return Err(Error::Message(
                "explicit permission is required before publishing this contract".into(),
            ));
        }
        let output = record
            .manifest
            .contract_outputs
            .iter()
            .find(|output| output.entity_ref == submission.entity_ref)
            .ok_or_else(|| {
                Error::Message("plan has no generated contract output for this item".into())
            })?;
        let allowed_refs = record
            .manifest
            .work_items
            .iter()
            .map(|item| item.entity_ref.as_str())
            .chain(record.manifest.context_refs.iter().map(String::as_str))
            .chain(record.manifest.excluded_refs.iter().map(String::as_str))
            .collect::<std::collections::BTreeSet<_>>();
        for token in submission.body.split_whitespace() {
            let reference = token.trim_matches(|character: char| {
                matches!(character, '`' | ',' | '.' | ')' | '(' | '[' | ']' | ';')
            });
            if reference.starts_with("urn:ssw:") && !allowed_refs.contains(reference) {
                return Err(Error::Message(
                    "generated contract references an entity outside the selected plan".into(),
                ));
            }
        }
        self.validate_plan_scope_authority(&record, "contract")
            .await?;
        let metadata = GeneratedContractMetadata {
            schema_version: GENERATED_CONTRACT_SCHEMA_VERSION.into(),
            project_id: self.project_id.to_string(),
            plan_id: record.manifest.plan_id.clone(),
            scope_ref: record.manifest.scope_ref.clone(),
            semantic_version: record.manifest.version.clone(),
            entity_ref: submission.entity_ref,
            base_graph_revision: record.manifest.graph_revision.clone(),
            body_hash: format!("{:x}", Sha256::digest(submission.body.as_bytes())),
        };
        let physical =
            serialize_generated_contract(&metadata, self.project_id.as_str(), &submission.body)
                .map_err(Error::Message)?;
        let receipt = self
            .app
            .write_generated_contract(
                &output.document_path,
                &physical,
                &submission.body,
                &submission.expected_document_revision,
            )
            .await?;
        for _ in 0..50 {
            if !self
                .app
                .generated_publication_pending(&output.document_path)
                .await
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let published_revision = self.graph.summary().await.revision;
        self.workflows.lock().await.record_contract_publication(
            &record.manifest.plan_id,
            record.progress.progress_revision,
            receipt.path.clone(),
            published_revision,
        )?;
        Ok(receipt)
    }

    pub async fn complete_build_plan(
        &self,
        request: CompleteBuildPlanRequest,
    ) -> Result<BuildPlanRecord> {
        let record = self.workflows.lock().await.plan(&request.plan_id)?;
        let graph_revision = self
            .validate_plan_scope_authority(&record, "completion")
            .await?
            .revision;
        let current = self.workflows.lock().await.plan(&request.plan_id)?;
        if current
            .evidence
            .node_status_transitions
            .values()
            .any(|t| !t.applied)
        {
            return Err(Error::Message(
                "wait for graph publication or save pending diagram edits before completing node status publication".into(),
            ));
        }
        self.workflows.lock().await.complete_plan(
            &request.plan_id,
            request.expected_progress_revision,
            graph_revision,
            request.checks,
        )
    }

    pub async fn request_build(
        &self,
        diagram_path: String,
        source_revision: String,
        selected_entity_ref: Option<String>,
    ) -> Result<BuildRequest> {
        let path = self.app.resolve(&diagram_path, false)?;
        if !matches!(
            path.extension().and_then(|value| value.to_str()),
            Some("bpmn" | "cmmn")
        ) {
            return Err(Error::Message(
                "Play requires an active BPMN or CMMN diagram".into(),
            ));
        }
        let current = format!("sha256:{:x}", Sha256::digest(fs::read(path)?));
        if current != source_revision {
            return Err(Error::RevisionConflict {
                path: diagram_path,
                expected: source_revision,
                current,
            });
        }
        let graph_revision = self.graph.summary().await.revision;
        let previous_revision = self
            .workflows
            .lock()
            .await
            .build()
            .map(|request| request.request_revision)
            .unwrap_or(0);
        let request = BuildRequest {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            request_id: random_hex(12),
            project_id: self.project_id.to_string(),
            diagram_path,
            source_revision: current,
            graph_revision,
            selected_entity_ref,
            request_revision: previous_revision + 1,
            state: BuildState::Ready,
            changed_paths: vec![],
            checks: BTreeMap::new(),
            diagnostic: None,
            updated_at_epoch_ms: now_epoch_ms(),
        };
        let request = self.workflows.lock().await.save_build(request)?;
        self.emit("buildReady", None, Some(request.request_id.clone()))
            .await;
        Ok(request)
    }

    pub async fn build_request(&self) -> Result<Option<BuildRequest>> {
        let Some(mut request) = self.workflows.lock().await.projected_build() else {
            return Ok(None);
        };
        if request.request_id.starts_with("plan-") || request.request_id.starts_with("legacy-") {
            return Ok(Some(request));
        }
        if matches!(request.state, BuildState::Ready | BuildState::Building) {
            let path = self.app.resolve(&request.diagram_path, false)?;
            let current = format!("sha256:{:x}", Sha256::digest(fs::read(path)?));
            if current != request.source_revision {
                request.state = BuildState::Stale;
                request.request_revision += 1;
                request.diagnostic =
                    Some("diagram changed; click Play again to build the current model".into());
                request.updated_at_epoch_ms = now_epoch_ms();
                self.workflows.lock().await.save_build(request.clone())?;
                self.emit("buildStale", None, Some(request.request_id.clone()))
                    .await;
            }
        }
        Ok(Some(request))
    }

    pub async fn update_build(&self, update: BuildUpdate) -> Result<BuildRequest> {
        let request = self.workflows.lock().await.update_build(update)?;
        let kind = match request.state {
            BuildState::Building => "buildStarted",
            BuildState::Complete => "buildComplete",
            BuildState::Failed => "buildFailed",
            _ => "buildUpdated",
        };
        self.emit(kind, None, Some(request.request_id.clone()))
            .await;
        Ok(request)
    }

    pub async fn health(&self, browser_url: String) -> DaemonHealth {
        let graph = self.graph.summary().await;
        let pending = self
            .workflows
            .lock()
            .await
            .proposals
            .values()
            .filter(|value| !value.state.terminal())
            .count();
        let refresh = self.graph.refresh_status_public().await;
        DaemonHealth {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            project_id: self.project_id.to_string(),
            generation: self.generation.to_string(),
            status: "healthy".into(),
            browser_url,
            active_graph_revision: graph.revision,
            pending_proposals: pending,
            browser_sessions: usize::from(self.session.read().await.is_some()),
            refresh_status: format!("{:?}", refresh.status),
            integration_versions: BTreeMap::from([
                ("daemon".into(), DAEMON_PROTOCOL_VERSION.into()),
                (
                    "delivery".into(),
                    crate::delivery_protocol::DELIVERY_PROTOCOL_VERSION.into(),
                ),
            ]),
        }
    }

    pub fn discovery(&self, http_url: String, rpc_port: u16) -> DaemonDiscovery {
        DaemonDiscovery {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            project_id: self.project_id.to_string(),
            project_root_hash: root_hash(&self.project),
            generation: self.generation.to_string(),
            pid: std::process::id(),
            http_url,
            rpc_port,
            token: self.token.to_string(),
            started_at_epoch_ms: now_epoch_ms(),
        }
    }

    fn touch(&self) {
        self.last_activity
            .store(now_epoch_ms() as u64, Ordering::Relaxed);
    }
    pub fn idle_for(&self, now: u128) -> std::time::Duration {
        if self.mcp_connections.load(Ordering::Relaxed) > 0 {
            return std::time::Duration::ZERO;
        }
        std::time::Duration::from_millis(
            now.saturating_sub(self.last_activity.load(Ordering::Relaxed) as u128) as u64,
        )
    }
}

impl crate::schematic_mcp::WorkflowBackend for ProjectRuntime {
    fn render_live_flow(
        &self,
        request: crate::live_design::FlowImageRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = std::result::Result<crate::live_design::FlowImage, String>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            crate::live_design::render(self, request)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn edit_live_design(
        &self,
        request: crate::live_design::DesignRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = std::result::Result<crate::live_design::DesignResult, String>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            crate::live_design::edit(self, request)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn live_state(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = std::result::Result<crate::live_sessions::LiveState, String>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            ProjectRuntime::live_state(self)
                .await
                .map_err(|e| e.to_string())
        })
    }
    fn live_command(
        &self,
        command: crate::live_sessions::Command,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<serde_json::Value, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            ProjectRuntime::live_command(self, command)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn open_design_workspace(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<RuntimeWorkspaceSnapshot, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.open_design_workspace()
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn save_interview(
        &self,
        record: InterviewRecord,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<InterviewRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.save_interview(record)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn submit_proposal(
        &self,
        record: ProposalRecord,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<ProposalRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.submit_proposal(record)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn get_proposal(
        &self,
        id: String,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<Option<ProposalRecord>, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.proposal(&id).await.map_err(|error| error.to_string()) })
    }
    fn cancel_proposal(
        &self,
        id: String,
        expected: u64,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<ProposalRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.cancel_proposal(&id, expected)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn get_build(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<Option<BuildRequest>, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.build_request()
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn update_build(
        &self,
        update: BuildUpdate,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildRequest, String>> + Send + '_,
        >,
    > {
        Box::pin(async move {
            self.update_build(update)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn create_build_plan(
        &self,
        request: CreateBuildPlanRequest,
        scope_ref: Option<String>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildPlanRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            let result = if let Some(scope_ref) = scope_ref {
                self.create_build_plan_for_scope(request, scope_ref).await
            } else {
                self.create_build_plan(request).await
            };
            result.map_err(|error| error.to_string())
        })
    }
    fn list_build_plans(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<BuildPlanSummary>> + Send + '_>>
    {
        Box::pin(async move { self.build_plans().await })
    }
    fn get_build_plan(
        &self,
        selector: String,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildPlanRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            let mut record = self
                .build_plan(&selector)
                .await
                .map_err(|error| error.to_string())?;
            let refs = record
                .manifest
                .work_items
                .iter()
                .flat_map(|item| {
                    std::iter::once(item.entity_ref.clone())
                        .chain(item.context_refs.iter().cloned())
                })
                .collect();
            let (entities, relations, _) = self.graph.plan_context(&refs).await;
            record.task_labels = readable_task_labels(&record, &entities, &relations);
            Ok(record)
        })
    }
    fn claim_next_build_item(
        &self,
        request: crate::delivery_protocol::BuildPlanClaimRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildPlanRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            if request.control_protocol.as_deref() != Some("3.0") {
                return Err("Upgrade build adapter: controlProtocol 3.0 is required; reload the build skill for shared plan selection and live activity phases".into());
            }
            self.claim_next_build_item(&request.plan_id, request.expected_progress_revision)
                .await
                .map_err(|e| e.to_string())?;
            let mut store = self.workflows.lock().await;
            let mut record = store.plan(&request.plan_id).map_err(|e| e.to_string())?;
            record.progress.execution.tracking.required = true;
            record.progress.progress_revision += 1;
            store
                .persist_mutable_plan(&mut record)
                .map_err(|e| e.to_string())?;
            store.builds.insert(request.plan_id, record.clone());
            Ok(record)
        })
    }
    fn control_build_plan(
        &self,
        request: crate::delivery_protocol::BuildControlRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildPlanRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            let plan_id = request.plan_id.clone();
            self.control_build_plan(request).await.map_err(|e| {
                let current = self
                    .workflows
                    .try_lock()
                    .ok()
                    .and_then(|store| store.plan(&plan_id).ok());
                serde_json::json!({"error": e.to_string(), "current": current}).to_string()
            })
        })
    }
    fn update_build_permission(
        &self,
        update: crate::delivery_protocol::BuildPermissionUpdate,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildPlanRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.update_build_permission(update)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn build_item_context(
        &self,
        plan_id: String,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildWorkItemContext, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.build_item_context(&plan_id)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn record_build_item(
        &self,
        completion: crate::delivery_protocol::BuildPlanCompletion,
        success: bool,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildPlanRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.record_build_item(completion, success)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn complete_build_plan(
        &self,
        request: CompleteBuildPlanRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = std::result::Result<BuildPlanRecord, String>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.complete_build_plan(request)
                .await
                .map_err(|error| error.to_string())
        })
    }
    fn publish_generated_contract(
        &self,
        submission: GeneratedContractSubmission,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = std::result::Result<
                        crate::delivery_protocol::DocumentRevision,
                        String,
                    >,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.publish_generated_contract(submission)
                .await
                .map_err(|error| error.to_string())
        })
    }
}

pub struct DaemonOwnership {
    project: PathBuf,
    generation: String,
}

struct OwnershipGuard {
    file: fs::File,
}

impl OwnershipGuard {
    fn lock(run: &Path) -> Result<Self> {
        fs::create_dir_all(run)?;
        let path = run.join("ownership.guard");
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            use std::os::fd::AsRawFd;
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        Ok(Self { file })
    }
}

impl Drop for OwnershipGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let _ = unsafe { libc::flock(self.file.as_raw_fd(), libc::LOCK_UN) };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProcessObservation {
    Alive,
    Missing,
    Unobservable,
}

impl DaemonOwnership {
    pub fn acquire(project: &Path, discovery: &DaemonDiscovery) -> Result<Self> {
        let run = project.join(".ss/run");
        fs::create_dir_all(&run)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&run, fs::Permissions::from_mode(0o700))?;
        }
        let _guard = OwnershipGuard::lock(&run)?;
        let lock = run.join("daemon.lock");
        match OpenOptions::new().create_new(true).write(true).open(&lock) {
            Ok(mut file) => {
                file.write_all(discovery.generation.as_bytes())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&lock, fs::Permissions::from_mode(0o600))?;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(Error::Message("project daemon is already owned".into()));
            }
            Err(error) => return Err(error.into()),
        }
        let path = run.join("daemon.json");
        atomic_json(&path, discovery)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        }
        Ok(Self {
            project: project.to_path_buf(),
            generation: discovery.generation.clone(),
        })
    }

    pub fn discovery(project: &Path) -> Result<Option<DaemonDiscovery>> {
        read_json(&project.join(".ss/run/daemon.json"))
    }

    pub fn reclaim_stale(project: &Path) -> Result<bool> {
        Self::reclaim_stale_with(project, process_observation)
    }

    fn reclaim_stale_with(
        project: &Path,
        observe: impl FnOnce(u32) -> ProcessObservation,
    ) -> Result<bool> {
        let run = project.join(".ss/run");
        let _guard = OwnershipGuard::lock(&run)?;
        let Some(discovery) = Self::discovery(project)? else {
            return Ok(false);
        };
        if observe(discovery.pid) != ProcessObservation::Missing {
            return Ok(false);
        }
        if Self::discovery(project)?
            .is_none_or(|current| current.generation != discovery.generation)
            || fs::read_to_string(run.join("daemon.lock"))
                .ok()
                .is_none_or(|generation| generation != discovery.generation)
        {
            return Ok(false);
        }
        for path in [run.join("daemon.json"), run.join("daemon.lock")] {
            if path.exists() {
                fs::remove_file(path)?;
            }
        }
        Ok(true)
    }

    pub fn healthy_discovery(project: &Path) -> Result<Option<DaemonDiscovery>> {
        let Some(discovery) = Self::discovery(project)? else {
            return Ok(None);
        };
        let local = discovery.http_url.starts_with("http://127.0.0.1:")
            || discovery.http_url.starts_with("http://localhost:")
            || discovery.http_url.starts_with("http://[::1]:");
        if discovery.protocol_version == DAEMON_PROTOCOL_VERSION
            && discovery.project_id == project_id(project)?
            && discovery.rpc_port != 0
            && local
            && process_observation(discovery.pid) != ProcessObservation::Missing
        {
            Ok(Some(discovery))
        } else {
            Ok(None)
        }
    }
}

pub fn stop_daemon(project: &Path) -> Result<bool> {
    let project = canonical_project(project)?;
    let Some(discovery) = DaemonOwnership::healthy_discovery(&project)? else {
        let _ = DaemonOwnership::reclaim_stale(&project)?;
        return Ok(false);
    };
    #[cfg(unix)]
    let status = std::process::Command::new("kill")
        .arg(discovery.pid.to_string())
        .status()?;
    #[cfg(windows)]
    let status = std::process::Command::new("taskkill")
        .args(["/PID", &discovery.pid.to_string()])
        .status()?;
    Ok(status.success())
}

impl Drop for DaemonOwnership {
    fn drop(&mut self) {
        let run = self.project.join(".ss/run");
        let Ok(_guard) = OwnershipGuard::lock(&run) else {
            return;
        };
        if Self::discovery(&self.project)
            .ok()
            .flatten()
            .is_some_and(|value| value.generation == self.generation)
        {
            let _ = fs::remove_file(run.join("daemon.json"));
            let _ = fs::remove_file(run.join("daemon.lock"));
        }
    }
}

fn process_observation(pid: u32) -> ProcessObservation {
    #[cfg(unix)]
    {
        let Ok(pid) = i32::try_from(pid) else {
            return ProcessObservation::Missing;
        };
        if pid <= 0 {
            return ProcessObservation::Missing;
        }
        if Path::new(&format!("/proc/{pid}")).exists() {
            return ProcessObservation::Alive;
        }
        if unsafe { libc::kill(pid, 0) } == 0 {
            return ProcessObservation::Alive;
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::ESRCH) => ProcessObservation::Missing,
            Some(libc::EPERM) => ProcessObservation::Unobservable,
            _ => ProcessObservation::Unobservable,
        }
    }
    #[cfg(not(unix))]
    {
        if pid == std::process::id() {
            ProcessObservation::Alive
        } else {
            ProcessObservation::Unobservable
        }
    }
}

// This preference survives daemon discovery cleanup. If another application
// takes the old port, publish a new one rather than attaching to that service.
pub async fn bind_project_mcp(project: &Path) -> Result<tokio::net::TcpListener> {
    let path = project.join(".ss/run/mcp-port.json");
    let preferred = read_json::<u16>(&path)?.unwrap_or(0);
    let listener =
        match tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, preferred)).await {
            Ok(listener) => listener,
            Err(error) if preferred != 0 && error.kind() == std::io::ErrorKind::AddrInUse => {
                tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?
            }
            Err(error) => return Err(error.into()),
        };
    atomic_json(&path, &listener.local_addr()?.port())?;
    Ok(listener)
}

struct McpConnection(ProjectRuntime);
impl Drop for McpConnection {
    fn drop(&mut self) {
        self.0.touch();
        self.0.mcp_connections.fetch_sub(1, Ordering::Relaxed);
    }
}

pub async fn serve_private_mcp(
    listener: tokio::net::TcpListener,
    runtime: ProjectRuntime,
) -> Result<()> {
    loop {
        let (stream, peer) = listener.accept().await?;
        if !peer.ip().is_loopback() {
            continue;
        }
        let graph = runtime.graph.clone();
        runtime.mcp_connections.fetch_add(1, Ordering::Relaxed);
        let connection = McpConnection(runtime.clone());
        tokio::spawn(async move {
            let _connection = connection;
            let _ = crate::schematic_mcp::serve_mcp_stream(graph, stream).await;
        });
    }
}

/// Stable native MCP endpoint, shared by every chat in this project.
pub fn native_mcp_url(project: &Path) -> Result<String> {
    let path = project.join(".ss/run/mcp-http-port.json");
    let port = match read_json::<u16>(&path)? {
        Some(port) if port != 0 => port,
        _ => {
            let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
            let port = listener.local_addr()?.port();
            atomic_json(&path, &port)?;
            port
        }
    };
    Ok(format!("http://127.0.0.1:{port}/mcp"))
}

pub async fn bind_native_mcp(project: &Path) -> Result<tokio::net::TcpListener> {
    let url = native_mcp_url(project)?;
    let address = url.trim_start_matches("http://").trim_end_matches("/mcp");
    Ok(tokio::net::TcpListener::bind(address).await?)
}

pub async fn serve_native_mcp(
    listener: tokio::net::TcpListener,
    runtime: ProjectRuntime,
) -> Result<()> {
    use rmcp::transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    };
    let service: StreamableHttpService<crate::schematic_mcp::SchematicMcp, LocalSessionManager> =
        StreamableHttpService::new(
            move || {
                runtime.touch();
                Ok(runtime.graph.clone())
            },
            Default::default(),
            StreamableHttpServerConfig::default(),
        );
    axum::serve(listener, axum::Router::new().nest_service("/mcp", service)).await?;
    Ok(())
}

fn canonical_project(project: &Path) -> Result<PathBuf> {
    Ok(project.canonicalize()?)
}

const MCP_STARTUP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);

/// `ssw` starts one detached project service; subsequent invocations reuse it.
pub async fn start_project_service(project: PathBuf, open_browser: bool) -> Result<()> {
    let project = canonical_project(&project)?;
    if !project.join("schematics").is_dir() {
        return Err(Error::Message(
            "project has no confined schematics directory".into(),
        ));
    }
    crate::update_codex_config(&project)?;
    let _ = DaemonOwnership::reclaim_stale(&project)?;
    let discovery = match DaemonOwnership::healthy_discovery(&project)? {
        Some(discovery) => discovery,
        None => {
            let run = project.join(".ss/run");
            fs::create_dir_all(&run)?;
            let mut stderr = OpenOptions::new()
                .create(true)
                .append(true)
                .read(true)
                .open(run.join("service-error.log"))?;
            let stdout = OpenOptions::new()
                .create(true)
                .append(true)
                .open(run.join("service.log"))?;
            let mut command = std::process::Command::new(std::env::current_exe()?);
            command
                .args(["daemon", "--project"])
                .arg(&project)
                .stdin(std::process::Stdio::null())
                .stdout(stdout)
                .stderr(stderr.try_clone()?);
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                command.process_group(0);
            }
            let mut child = command.spawn()?;
            wait_for_discovery(&project, &mut child, &mut stderr).await?
        }
    };
    println!("Software Schematic project service: {}", discovery.http_url);
    println!("Native MCP: {}", native_mcp_url(&project)?);
    if open_browser {
        open::that(&discovery.http_url)
            .map_err(|e| Error::Message(format!("could not open browser: {e}")))?;
    }
    Ok(())
}

async fn wait_for_discovery(
    project: &Path,
    child: &mut std::process::Child,
    stderr: &mut fs::File,
) -> Result<DaemonDiscovery> {
    let deadline = tokio::time::Instant::now() + MCP_STARTUP_TIMEOUT;
    while tokio::time::Instant::now() < deadline {
        if let Some(discovery) = DaemonOwnership::discovery(project)?
            && discovery.protocol_version == DAEMON_PROTOCOL_VERSION
            && process_observation(discovery.pid) != ProcessObservation::Missing
        {
            return Ok(discovery);
        }
        if let Some(status) = child.try_wait()? {
            if let Some(discovery) = DaemonOwnership::healthy_discovery(project)? {
                return Ok(discovery);
            }
            let mut diagnostic = String::new();
            stderr.rewind()?;
            stderr.take(8192).read_to_string(&mut diagnostic)?;
            return Err(Error::Message(format!(
                "project daemon exited during startup ({status}): {}",
                diagnostic.trim()
            )));
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    Err(Error::Message(format!(
        "project daemon did not become ready within {} seconds; inspect daemon startup diagnostics",
        MCP_STARTUP_TIMEOUT.as_secs()
    )))
}

async fn connect_project_mcp(project: &Path) -> Result<tokio::net::TcpStream> {
    if !project.join("schematics").is_dir() {
        return Err(Error::Message(
            "project has no confined schematics directory".into(),
        ));
    }
    let _ = DaemonOwnership::reclaim_stale(&project)?;
    let discovery = match DaemonOwnership::discovery(&project)? {
        Some(value)
            if process_observation(value.pid) != ProcessObservation::Missing
                && value.protocol_version == DAEMON_PROTOCOL_VERSION =>
        {
            value
        }
        _ => {
            let executable = std::env::current_exe()?;
            let mut stderr = tempfile::tempfile()?;
            let mut child = std::process::Command::new(executable)
                .args(["serve", "--project"])
                .arg(&project)
                .arg("--no-open")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(stderr.try_clone()?)
                .spawn()?;
            wait_for_discovery(&project, &mut child, &mut stderr).await?
        }
    };
    if discovery.project_id != project_id(&project)? || discovery.rpc_port == 0 {
        return Err(Error::Message(
            "daemon discovery does not match this project or lacks MCP transport".into(),
        ));
    }
    let address = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, discovery.rpc_port));
    Ok(tokio::net::TcpStream::connect(address).await?)
}

pub async fn serve_mcp_proxy(project: PathBuf) -> Result<()> {
    let project = canonical_project(&project)?;
    if !project.join("schematics").is_dir() {
        return Err(Error::Message(
            "project has no confined schematics directory".into(),
        ));
    }
    eprintln!(
        "Software Schematic MCP proxy project={}",
        project
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("project")
    );
    relay_mcp(&project, tokio::io::stdin(), tokio::io::stdout()).await
}

type McpSocket = tokio::io::Lines<BufReader<tokio::net::TcpStream>>;

async fn resume_mcp(project: &Path, initialize: Option<&str>) -> Result<McpSocket> {
    let mut socket = BufReader::new(connect_project_mcp(project).await?);
    if let Some(initialize) = initialize {
        socket.get_mut().write_all(initialize.as_bytes()).await?;
        let mut reply = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(30),
            socket.read_line(&mut reply),
        )
        .await
        .map_err(|_| Error::Message("MCP reconnect initialization timed out".into()))??;
        let reply: serde_json::Value = serde_json::from_str(&reply)
            .map_err(|e| Error::Message(format!("MCP reconnect initialization: {e}")))?;
        if reply.get("result").is_none() {
            return Err(Error::Message("MCP reconnect initialization failed".into()));
        }
        socket
            .get_mut()
            .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
            .await?;
    }
    Ok(socket.lines())
}

async fn relay_mcp(
    project: &Path,
    input: impl tokio::io::AsyncRead + Unpin,
    mut output: impl tokio::io::AsyncWrite + Unpin,
) -> Result<()> {
    let mut input = BufReader::new(input).lines();
    let mut socket: Option<McpSocket> = None;
    let mut initialize: Option<String> = None;
    let mut pending = BTreeMap::<String, serde_json::Value>::new();
    loop {
        tokio::select! {
            line = input.next_line() => {
                let Some(mut line) = line? else { return Ok(()); };
                line.push('\n');
                let message: serde_json::Value = serde_json::from_str(&line)
                    .map_err(|e| Error::Message(format!("invalid MCP JSON: {e}")))?;
                if socket.is_none() {
                    match resume_mcp(project, initialize.as_deref()).await {
                        Ok(connected) => socket = Some(connected),
                        Err(error) => {
                            eprintln!("MCP connection unavailable: {error}");
                            if let Some(id) = message.get("id") {
                                write_mcp_disconnect(&mut output, id.clone()).await?;
                            }
                            continue;
                        }
                    }
                }
                if message["method"] == "initialize" {
                    initialize = Some(line.clone());
                }
                if message.get("method").is_some() && let Some(id) = message.get("id") {
                    pending.insert(id.to_string(), id.clone());
                }
                if socket.as_mut().unwrap().get_mut().get_mut().write_all(line.as_bytes()).await.is_err() {
                    socket = None;
                } else {
                    continue;
                }
            }
            result = async { socket.as_mut().unwrap().next_line().await }, if socket.is_some() => {
                match result {
                    Ok(Some(mut reply)) => {
                        reply.push('\n');
                        if let Ok(message) = serde_json::from_str::<serde_json::Value>(&reply)
                            && message.get("method").is_none()
                            && let Some(id) = message.get("id") {
                            pending.remove(&id.to_string());
                        }
                        output.write_all(reply.as_bytes()).await?;
                        output.flush().await?;
                        continue;
                    }
                    _ => socket = None,
                }
            }
        }
        // Never replay interrupted calls: a mutation may already have committed.
        // Keep host stdio open and establish a new daemon session on the next call.
        for (_, id) in std::mem::take(&mut pending) {
            write_mcp_disconnect(&mut output, id).await?;
        }
    }
}

async fn write_mcp_disconnect(
    output: &mut (impl tokio::io::AsyncWrite + Unpin),
    id: serde_json::Value,
) -> Result<()> {
    let mut reply = serde_json::json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"Schematic daemon connection interrupted. The bridge remains available and reconnects on the next call. Read current model/revisions before retrying changes; the interrupted operation may have been saved."}}).to_string();
    reply.push('\n');
    output.write_all(reply.as_bytes()).await?;
    output.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery_protocol::{ProposalDecisionKind, ProposalState};

    #[derive(Default)]
    struct RecordingLauncher {
        targets: std::sync::Mutex<Vec<String>>,
        fail: bool,
    }

    impl BrowserLauncher for RecordingLauncher {
        fn open(&self, target: &str) -> std::result::Result<(), String> {
            self.targets.lock().unwrap().push(target.into());
            if self.fail {
                Err("sensitive launcher failure".into())
            } else {
                Ok(())
            }
        }
    }

    fn fixture() -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir_all(directory.path().join(".ss")).unwrap();
        fs::create_dir_all(directory.path().join("schematics")).unwrap();
        fs::write(directory.path().join(".ss/project-id"), "runtime-project\n").unwrap();
        fs::write(
            directory.path().join("schematics/main.cmmn"),
            "<definitions/>",
        )
        .unwrap();
        directory
    }

    fn planning_fixture() -> tempfile::TempDir {
        let directory = fixture();
        fs::write(
            directory.path().join("schematics/main.cmmn"),
            r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop" ssw:lifecycleVersion="live-1"><cmmn:task id="Checkout" name="Checkout" ssw:implementationStatus="modify"/><cmmn:task id="Archive" name="Archive" ssw:implementationStatus="locked"/></cmmn:definitions>"#,
        )
        .unwrap();
        directory
    }

    async fn wait_for_graph_refresh(runtime: &ProjectRuntime) {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let status = runtime.graph.refresh_status_public().await.status;
                if !matches!(
                    status,
                    crate::schematic_mcp::GraphRefreshStatus::Queued
                        | crate::schematic_mcp::GraphRefreshStatus::Processing
                ) {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    fn proposal(id: &str) -> ProposalRecord {
        ProposalRecord {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            proposal_id: id.into(),
            interview_id: "interview".into(),
            project_id: "runtime-project".into(),
            origin: "codex".into(),
            operation_registry_version: crate::assistant::SCHEMA_VERSION.into(),
            source_revisions: BTreeMap::from([("main.cmmn".into(), "sha256:one".into())]),
            diagram_path: "main.cmmn".into(),
            summary: "Add work".into(),
            assumptions: vec![],
            warnings: vec![],
            operations: vec![serde_json::json!({"type":"add_plan_item","nodeId":"Task_1"})],
            state: ProposalState::AwaitingReview,
            state_revision: 1,
            receipt: None,
            diagnostic: None,
            updated_at_epoch_ms: now_epoch_ms(),
        }
    }

    fn build_plan(
        id: &str,
        scope: &str,
        fingerprint: &str,
        state: BuildPlanState,
    ) -> BuildPlanRecord {
        let item = BuildWorkItem {
            modification_policy: crate::delivery_protocol::ModificationPolicy::Automatic,
            work_item_id: "work-one".into(),
            entity_ref: scope.into(),
            label: "One".into(),
            element_type: "bpmn:task".into(),
            phase: 1,
            depends_on: vec![],
            context_refs: vec![],
            generated_contract: false,
            baseline: crate::delivery_protocol::BuildBaseline {
                behavior: "Verify modeled baseline".into(),
                checks: vec!["baseline".into()],
                exclusions: vec!["Optional replay".into()],
            },
        };
        BuildPlanRecord {
            chat: Default::default(),
            suspended: false,
            suspended_source_revision: None,
            suspension_source_inventory: None,
            task_labels: BTreeMap::new(),
            manifest: BuildPlanManifest {
                task_groups: vec![],
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: id.into(),
                project_id: "runtime-project".into(),
                scope_ref: scope.into(),
                scope_label: "One".into(),
                version: SemanticVersion::new(1, 0, 0),
                scope_contract_revision: fingerprint.into(),
                source_manifest_revision: "sha256:source".into(),
                graph_revision: "sha256:graph".into(),
                diagram_path: "main.cmmn".into(),
                selected_entity_ref: Some("One".into()),
                work_items: vec![item],
                context_refs: vec![],
                excluded_refs: vec![],
                contract_outputs: vec![],
                created_at_epoch_ms: 1,
            },
            progress: BuildPlanProgress {
                execution: Default::default(),
                permissions: BTreeMap::new(),
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: id.into(),
                progress_revision: 1,
                state,
                work_item_states: BTreeMap::from([(
                    "work-one".into(),
                    if state == BuildPlanState::Complete {
                        BuildWorkItemState::Complete
                    } else {
                        BuildWorkItemState::Pending
                    },
                )]),
                active_claim: None,
                diagnostic: None,
                updated_at_epoch_ms: 1,
            },
            evidence: BuildPlanEvidence {
                node_status_transitions: BTreeMap::new(),
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                plan_id: id.into(),
                evidence_revision: 1,
                items: BTreeMap::new(),
                changed_paths: vec![],
                checks: BTreeMap::from([("baseline".into(), "passed".into())]),
                generated_contracts: vec![],
                completion_graph_revision: None,
            },
        }
    }

    #[tokio::test]
    async fn active_early_goals_keep_continuous_runtime_alive_until_paused() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        assert!(!runtime.continuous_build_requested().await);
        let opened = runtime
            .live_command(crate::live_sessions::Command::Open {
                chat_id: "early".into(),
                name: "Future design".into(),
                goal: "Build the future documented feature".into(),
            })
            .await
            .unwrap();
        assert!(runtime.continuous_build_requested().await);
        runtime
            .live_command(crate::live_sessions::Command::Execute {
                session_id: opened["sessionId"].as_str().unwrap().into(),
                running: false,
                task_id: None,
                scope_ref: None,
            })
            .await
            .unwrap();
        assert!(!runtime.continuous_build_requested().await);
    }

    #[tokio::test]
    async fn proxy_waits_for_cold_start_beyond_old_five_second_limit() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let discovery = runtime.discovery("http://127.0.0.1:12345".into(), 12346);
        let project = directory.path().to_path_buf();
        let publisher = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(6)).await;
            DaemonOwnership::acquire(&project, &discovery).unwrap()
        });
        let mut child = std::process::Command::new("sleep")
            .arg("15")
            .spawn()
            .unwrap();
        let mut stderr = tempfile::tempfile().unwrap();
        let result = wait_for_discovery(directory.path(), &mut child, &mut stderr).await;
        let _ = child.kill();
        let _ = child.wait();
        let _ownership = publisher.await.unwrap();
        assert_eq!(result.unwrap().project_id, "runtime-project");
    }

    #[tokio::test]
    async fn mcp_bridge_reconnects_without_replaying_interrupted_mutation() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let discovery = runtime.discovery(
            "http://127.0.0.1:1".into(),
            listener.local_addr().unwrap().port(),
        );
        let _ownership = DaemonOwnership::acquire(directory.path(), &discovery).unwrap();
        let daemon = tokio::spawn(async move {
            for attempt in 0..2 {
                let (stream, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(stream);
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                let init: serde_json::Value = serde_json::from_str(&line).unwrap();
                assert_eq!(init["method"], "initialize");
                socket
                    .get_mut()
                    .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n")
                    .await
                    .unwrap();
                line.clear();
                socket.read_line(&mut line).await.unwrap();
                assert!(line.contains("notifications/initialized"));
                line.clear();
                socket.read_line(&mut line).await.unwrap();
                let call: serde_json::Value = serde_json::from_str(&line).unwrap();
                if attempt == 0 {
                    assert_eq!(call["id"], 2);
                    // The write may have committed; lose the response.
                } else {
                    assert_eq!(call["id"], 3, "must not replay mutation 2");
                    socket
                        .get_mut()
                        .write_all(
                            b"{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"reconnected\":true}}\n",
                        )
                        .await
                        .unwrap();
                }
            }
        });
        let (host, bridge) = tokio::io::duplex(8192);
        let (input, output) = tokio::io::split(bridge);
        let project = directory.path().to_path_buf();
        let bridge = tokio::spawn(async move { relay_mcp(&project, input, output).await });
        let mut host = BufReader::new(host);
        host.get_mut()
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
            .await
            .unwrap();
        let mut reply = String::new();
        host.read_line(&mut reply).await.unwrap();
        assert!(reply.contains("result"));
        host.get_mut().write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\"}\n").await.unwrap();
        reply.clear();
        host.read_line(&mut reply).await.unwrap();
        assert!(reply.contains("interrupted"));
        assert!(reply.contains("may have been saved"));
        host.get_mut()
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/list\"}\n")
            .await
            .unwrap();
        reply.clear();
        host.read_line(&mut reply).await.unwrap();
        assert!(reply.contains("reconnected"), "{reply}");
        drop(host);
        bridge.await.unwrap().unwrap();
        daemon.await.unwrap();
    }

    #[tokio::test]
    async fn mcp_port_survives_restart_and_recovers_from_collision() {
        let directory = tempfile::tempdir().unwrap();
        let first = bind_project_mcp(directory.path()).await.unwrap();
        let port = first.local_addr().unwrap().port();
        drop(first);
        let restarted = bind_project_mcp(directory.path()).await.unwrap();
        assert_eq!(restarted.local_addr().unwrap().port(), port);
        let replacement = bind_project_mcp(directory.path()).await.unwrap();
        let replacement_port = replacement.local_addr().unwrap().port();
        assert_ne!(replacement_port, port);
        assert_eq!(
            read_json::<u16>(&directory.path().join(".ss/run/mcp-port.json")).unwrap(),
            Some(replacement_port)
        );
    }

    #[test]
    fn attached_mcp_prevents_idle_shutdown_and_disconnect_resets_timer() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        runtime.last_activity.store(0, Ordering::Relaxed);
        runtime.mcp_connections.fetch_add(1, Ordering::Relaxed);
        let connection = McpConnection(runtime.clone());
        assert_eq!(runtime.idle_for(now_epoch_ms()), std::time::Duration::ZERO);
        drop(connection);
        assert_eq!(runtime.mcp_connections.load(Ordering::Relaxed), 0);
        assert!(runtime.idle_for(now_epoch_ms()).as_secs() < 1);
    }

    #[tokio::test]
    async fn native_http_mcp_serves_independent_clients_without_a_bridge() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        runtime
            .graph
            .attach_workflow(Arc::new(runtime.clone()))
            .await;
        let url = native_mcp_url(directory.path()).unwrap();
        let listener = bind_native_mcp(directory.path()).await.unwrap();
        let server = tokio::spawn(serve_native_mcp(listener, runtime));
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap();
        for tool in ["get_project_model", "get_live_sessions"] {
            let response = client.post(&url).header("Accept", "application/json, text/event-stream")
                .json(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"native-test","version":"1"}}}))
                .send().await.unwrap();
            assert!(response.status().is_success());
            let session = response
                .headers()
                .get("mcp-session-id")
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            assert!(response.text().await.unwrap().contains("serverInfo"));
            let notification = client
                .post(&url)
                .header("Accept", "application/json, text/event-stream")
                .header("mcp-session-id", &session)
                .header("MCP-Protocol-Version", "2025-03-26")
                .json(&serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
                .send()
                .await
                .unwrap();
            assert!(notification.status().is_success());
            let response = client.post(&url).header("Accept", "application/json, text/event-stream")
                .header("mcp-session-id", &session).header("MCP-Protocol-Version", "2025-03-26")
                .json(&serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool,"arguments":{}}}))
                .send().await.unwrap();
            assert!(response.status().is_success());
            let body = response.text().await.unwrap();
            assert!(body.contains("\"result\""), "{tool}: {body}");
            assert!(!body.contains("\"isError\":true"), "{tool}: {body}");
        }
        server.abort();
        let _ = server.await;
        let restarted = bind_native_mcp(directory.path()).await.unwrap();
        assert!(url.contains(&restarted.local_addr().unwrap().port().to_string()));
    }

    #[tokio::test]
    async fn private_mcp_initializes_without_authentication() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(serve_private_mcp(listener, runtime));
        let stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let mut stream = BufReader::new(stream);
        stream.get_mut().write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"1\"}}}\n").await.unwrap();
        let mut reply = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            stream.read_line(&mut reply),
        )
        .await
        .unwrap()
        .unwrap();
        let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["id"], 1);
        assert!(reply.get("result").is_some(), "{reply}");
        server.abort();
    }

    #[test]
    fn workflow_graph_tracks_node_progress_per_plan_separately_from_permission() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("builds.grafeo");
        let mut first = build_plan(
            "first",
            "urn:ssw:p:o#node",
            "scope",
            BuildPlanState::Complete,
        );
        let mut second = build_plan("second", "urn:ssw:p:o#node", "scope", BuildPlanState::Ready);
        for record in [&mut first, &mut second] {
            record.manifest.work_items[0].modification_policy =
                crate::delivery_protocol::ModificationPolicy::Ask;
            record.manifest.work_items[0].context_refs = vec!["urn:ssw:p:o#neighbor".into()];
            record.manifest.task_groups = vec![crate::delivery_protocol::BuildTaskGroup {
                anchor_ref: "urn:ssw:p:o#process".into(),
                label: "Process".into(),
                work_item_ids: vec!["work-one".into()],
                context_refs: vec!["urn:ssw:p:o#node".into()],
            }];
        }
        crate::workflow_graph::save(
            &path,
            &BTreeMap::from([("first".into(), first), ("second".into(), second)]),
        )
        .unwrap();
        let restored = crate::workflow_graph::load(&path).unwrap().unwrap();
        assert_eq!(
            restored["first"].progress.work_item_states["work-one"],
            BuildWorkItemState::Complete
        );
        assert_eq!(
            restored["second"].progress.work_item_states["work-one"],
            BuildWorkItemState::Pending
        );
        assert_eq!(
            restored["first"].manifest.work_items[0].modification_policy,
            crate::delivery_protocol::ModificationPolicy::Ask
        );
        let db = grafeo::GrafeoDB::import_snapshot(&fs::read(path).unwrap()).unwrap();
        let targets = db.execute("MATCH (t:BuildTask)-[:TARGETS]->(n:SchematicTarget) RETURN t.planId, t.state, n.entityRef").unwrap();
        assert_eq!(targets.rows().len(), 2);
        assert!(
            targets
                .rows()
                .iter()
                .all(|row| row[2].as_str() == Some("urn:ssw:p:o#node"))
        );
        assert_eq!(
            db.execute(
                "MATCH (g:BuildTaskGroup)-[:ANCHORED_TO]->(n:SchematicTarget) RETURN g.planId"
            )
            .unwrap()
            .rows()
            .len(),
            2
        );
    }

    #[test]
    fn permission_queue_denial_resume_and_changed_scope_fail_closed() {
        use crate::delivery_protocol::{
            BuildPermissionDecision as Decision, BuildPermissionUpdate, BuildWorkItemEvidence,
            ModificationPolicy,
        };
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut record = build_plan(
            "permissions",
            "urn:ssw:p:o#open",
            "sha256:scope",
            BuildPlanState::Ready,
        );
        record.manifest.work_items[0].modification_policy = ModificationPolicy::Ask;
        let mut automatic = record.manifest.work_items[0].clone();
        automatic.work_item_id = "work-two".into();
        automatic.entity_ref = "urn:ssw:p:o#automatic".into();
        automatic.modification_policy = ModificationPolicy::Automatic;
        record.manifest.work_items.push(automatic);
        record
            .manifest
            .excluded_refs
            .push("urn:ssw:p:o#locked".into());
        record
            .progress
            .work_item_states
            .insert("work-two".into(), BuildWorkItemState::Pending);
        store.save_plan(record).unwrap();
        let mut record = store.claim_next("permissions", 1).unwrap();
        assert!(!record.modification_authorized(&record.manifest.work_items[0]));
        let evidence = BuildWorkItemEvidence {
            work_item_id: "work-one".into(),
            changed_paths: vec!["src/open.rs".into()],
            physical_effects: vec!["Implement open behavior".into()],
            checks: BTreeMap::from([("baseline".into(), "passed".into())]),
            diagnostic: None,
        };
        assert!(
            store
                .record_result(
                    crate::delivery_protocol::BuildPlanCompletion {
                        plan_id: "permissions".into(),
                        expected_progress_revision: record.progress.progress_revision,
                        claim_token: record
                            .progress
                            .active_claim
                            .as_ref()
                            .unwrap()
                            .claim_token
                            .clone(),
                        evidence: evidence.clone(),
                    },
                    true
                )
                .is_err()
        );
        let request = BuildPermissionUpdate {
            plan_id: "permissions".into(),
            expected_progress_revision: record.progress.progress_revision,
            work_item_id: "work-one".into(),
            request_id: None,
            claim_token: Some(
                record
                    .progress
                    .active_claim
                    .as_ref()
                    .unwrap()
                    .claim_token
                    .clone(),
            ),
            affected_entity_refs: vec!["urn:ssw:p:o#open".into()],
            proposed_changes: "Update open behavior".into(),
            decision: Decision::Pending,
            user_response: None,
        };
        let mut forbidden = request.clone();
        forbidden
            .affected_entity_refs
            .push("urn:ssw:p:o#locked".into());
        assert!(store.update_permission(forbidden).is_err());
        let mut forged = request.clone();
        forged.decision = Decision::Approved;
        forged.user_response = Some("Play was clicked".into());
        assert!(store.update_permission(forged).is_err());
        record = store.update_permission(request.clone()).unwrap();
        assert!(record.progress.active_claim.is_none());
        assert_eq!(
            record.progress.work_item_states["work-one"],
            BuildWorkItemState::WaitingPermission
        );
        let permission_id = record.progress.permissions["work-one"].request_id.clone();
        assert!(
            store
                .complete_plan(
                    "permissions",
                    record.progress.progress_revision,
                    "sha256:graph".into(),
                    BTreeMap::new()
                )
                .is_err()
        );
        record = store
            .claim_next("permissions", record.progress.progress_revision)
            .unwrap();
        assert_eq!(
            record.progress.active_claim.as_ref().unwrap().work_item_id,
            "work-two"
        );
        record = store
            .record_result(
                crate::delivery_protocol::BuildPlanCompletion {
                    plan_id: "permissions".into(),
                    expected_progress_revision: record.progress.progress_revision,
                    claim_token: record
                        .progress
                        .active_claim
                        .as_ref()
                        .unwrap()
                        .claim_token
                        .clone(),
                    evidence: BuildWorkItemEvidence {
                        work_item_id: "work-two".into(),
                        changed_paths: vec!["src/auto.rs".into()],
                        ..evidence.clone()
                    },
                },
                true,
            )
            .unwrap();
        record = store
            .update_permission(BuildPermissionUpdate {
                expected_progress_revision: record.progress.progress_revision,
                request_id: Some(permission_id.clone()),
                decision: Decision::Denied,
                user_response: Some("No, leave this behavior unchanged".into()),
                ..request.clone()
            })
            .unwrap();
        assert!(
            store
                .claim_next("permissions", record.progress.progress_revision)
                .is_err()
        );
        assert!(record.evidence.items.get("work-one").is_none());
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        record = store.plan("permissions").unwrap();
        let mut decision = BuildPermissionUpdate {
            expected_progress_revision: record.progress.progress_revision,
            request_id: Some(permission_id),
            decision: Decision::Approved,
            user_response: Some("Yes, update the described open behavior".into()),
            ..request
        };
        let mut expanded = decision.clone();
        expanded
            .proposed_changes
            .push_str(" and add an extra feature");
        assert!(store.update_permission(expanded).is_err());
        let mut silent = decision.clone();
        silent.user_response = None;
        assert!(store.update_permission(silent).is_err());
        record = store.update_permission(decision.clone()).unwrap();
        assert!(record.modification_authorized(&record.manifest.work_items[0]));
        decision.expected_progress_revision = record.progress.progress_revision;
        assert!(store.update_permission(decision).is_err());
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        record = store.plan("permissions").unwrap();
        assert!(record.modification_authorized(&record.manifest.work_items[0]));
        let mut changed_scope = record.clone();
        changed_scope.manifest.scope_contract_revision = "sha256:new-scope".into();
        assert!(!changed_scope.modification_authorized(&changed_scope.manifest.work_items[0]));
        let mut blocked = record.clone();
        blocked.manifest.work_items[0].modification_policy = ModificationPolicy::Block;
        assert!(!blocked.modification_authorized(&blocked.manifest.work_items[0]));
        record = store
            .claim_next("permissions", record.progress.progress_revision)
            .unwrap();
        // Expanding approved work creates a new pending request, revoking authority until another answer.
        let expanded = BuildPermissionUpdate {
            plan_id: "permissions".into(),
            expected_progress_revision: record.progress.progress_revision,
            work_item_id: "work-one".into(),
            request_id: None,
            claim_token: Some(
                record
                    .progress
                    .active_claim
                    .as_ref()
                    .unwrap()
                    .claim_token
                    .clone(),
            ),
            affected_entity_refs: vec!["urn:ssw:p:o#open".into()],
            proposed_changes: "Update open behavior and its documentation".into(),
            decision: Decision::Pending,
            user_response: None,
        };
        record = store.update_permission(expanded.clone()).unwrap();
        assert!(!record.modification_authorized(&record.manifest.work_items[0]));
        record = store
            .update_permission(BuildPermissionUpdate {
                expected_progress_revision: record.progress.progress_revision,
                request_id: Some(record.progress.permissions["work-one"].request_id.clone()),
                decision: Decision::Approved,
                user_response: Some("Yes, include the described documentation update".into()),
                ..expanded
            })
            .unwrap();
        record = store
            .claim_next("permissions", record.progress.progress_revision)
            .unwrap();
        record = store
            .record_result(
                crate::delivery_protocol::BuildPlanCompletion {
                    plan_id: "permissions".into(),
                    expected_progress_revision: record.progress.progress_revision,
                    claim_token: record
                        .progress
                        .active_claim
                        .as_ref()
                        .unwrap()
                        .claim_token
                        .clone(),
                    evidence,
                },
                true,
            )
            .unwrap();
        assert_eq!(
            store
                .complete_plan(
                    "permissions",
                    record.progress.progress_revision,
                    "sha256:graph".into(),
                    BTreeMap::new()
                )
                .unwrap()
                .progress
                .state,
            BuildPlanState::Complete
        );
    }

    #[test]
    fn versioned_build_store_is_atomic_immutable_resumable_and_recovers_claims() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        assert!(matches!(
            store.version_decision("urn:ssw:p:o#one", "sha256:a", None, None).unwrap(),
            VersionDecision::Create(version) if version == SemanticVersion::new(1, 0, 0)
        ));
        let record = build_plan(
            "plan-one",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        store.save_plan(record.clone()).unwrap();
        assert!(store.root.join("builds.grafeo").is_file());
        assert!(!store.root.join("builds/plan-one/manifest.json").exists());
        assert!(matches!(
            store
                .version_decision("urn:ssw:p:o#one", "sha256:a", None, None)
                .unwrap(),
            VersionDecision::Resume(_)
        ));
        assert!(
            matches!(store.version_decision("urn:ssw:p:o#one", "sha256:b", None, None).unwrap(), VersionDecision::Create(version) if version==SemanticVersion::new(1,0,1))
        );
        assert!(matches!(
            store
                .version_decision(
                    "urn:ssw:p:o#one",
                    "sha256:b",
                    Some(SemanticBump::Fix),
                    Some(&SemanticVersion::new(1, 0, 0)),
                )
                .unwrap(),
            VersionDecision::Create(version) if version == SemanticVersion::new(1, 0, 1)
        ));
        assert!(
            store
                .version_decision(
                    "urn:ssw:p:o#one",
                    "sha256:b",
                    Some(SemanticBump::Fix),
                    Some(&SemanticVersion::new(0, 9, 0)),
                )
                .is_err()
        );
        let mut changed_manifest = record.clone();
        changed_manifest.manifest.scope_label = "Changed".into();
        assert!(store.save_plan(changed_manifest).is_err());

        let claimed = store.claim_next("plan-one", 1).unwrap();
        assert!(claimed.progress.active_claim.is_some());
        assert!(store.claim_next("plan-one", 1).is_err());
        drop(store);
        let recovered = WorkflowStore::open(directory.path()).unwrap();
        let recovered = recovered.plan("plan-one").unwrap();
        assert!(recovered.progress.active_claim.is_none());
        assert_eq!(
            recovered.progress.work_item_states["work-one"],
            BuildWorkItemState::Pending
        );
    }

    #[test]
    fn migrates_legacy_play_without_touching_schematics() {
        let directory = fixture();
        let before = fs::read(directory.path().join("schematics/main.cmmn")).unwrap();
        let legacy = BuildRequest {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            request_id: "old".into(),
            project_id: "runtime-project".into(),
            diagram_path: "main.cmmn".into(),
            source_revision: "sha256:source".into(),
            graph_revision: "sha256:graph".into(),
            selected_entity_ref: Some("Task_1".into()),
            request_revision: 1,
            state: BuildState::Ready,
            changed_paths: vec![],
            checks: BTreeMap::from([("baseline".into(), "passed".into())]),
            diagnostic: None,
            updated_at_epoch_ms: 1,
        };
        fs::create_dir_all(directory.path().join(".ss/workflows")).unwrap();
        atomic_json(&directory.path().join(".ss/workflows/play.json"), &legacy).unwrap();
        let store = WorkflowStore::open(directory.path()).unwrap();
        assert_eq!(store.plans().len(), 1);
        assert_eq!(store.plans()[0].version, SemanticVersion::new(1, 0, 0));
        assert_eq!(store.plans()[0].state, BuildPlanState::Ready);
        assert_eq!(
            fs::read(directory.path().join("schematics/main.cmmn")).unwrap(),
            before
        );
    }

    #[test]
    fn one_root_supports_parallel_steps_with_independent_reports_and_write_boundaries() {
        use crate::delivery_protocol::{
            BuildActivityPhase as Phase, BuildControlAction as A, BuildStep,
        };
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut r = store
            .save_plan(build_plan(
                "parallel",
                "urn:ssw:p:o#root",
                "sha256:p",
                BuildPlanState::Ready,
            ))
            .unwrap();
        r = store
            .claim_next("parallel", r.progress.progress_revision)
            .unwrap();
        let step = |id: &str, read_only: bool, paths: Vec<String>| BuildStep {
            id: id.into(),
            work_item_id: Some("work-one".into()),
            label: format!("Verify {id} behavior"),
            outcome: "A bounded baseline outcome".into(),
            checks: vec!["verified".into()],
            parallel: true,
            read_only,
            read_paths: if read_only {
                vec!["tests/independent_checks.rs".into()]
            } else {
                Vec::new()
            },
            write_paths: paths,
            ..Default::default()
        };
        let mut exclusive = step("exclusive", false, vec![]);
        exclusive.parallel = false;
        r = command(
            &mut store,
            &r,
            A::PublishSteps {
                steps: vec![
                    step("checks", true, vec![]),
                    step("author", false, vec!["src/repayment.rs".into()]),
                    step("overlap", false, vec!["src/Repayment.rs".into()]),
                    step(
                        "readconflict",
                        false,
                        vec!["tests/independent_checks.rs".into()],
                    ),
                    exclusive,
                ],
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "checks".into(),
            },
        )
        .unwrap();
        assert!(
            command(
                &mut store,
                &r,
                A::StartStep {
                    step_id: "checks".into()
                }
            )
            .is_err()
        );
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "author".into(),
            },
        )
        .unwrap();
        assert_eq!(r.progress.execution.tracking.active_steps.len(), 2);
        assert!(
            command(
                &mut store,
                &r,
                A::StartStep {
                    step_id: "readconflict".into()
                }
            )
            .is_err()
        );
        assert!(
            command(
                &mut store,
                &r,
                A::StartStep {
                    step_id: "overlap".into()
                }
            )
            .is_err()
        );
        assert!(
            command(
                &mut store,
                &r,
                A::StartStep {
                    step_id: "exclusive".into()
                }
            )
            .is_err()
        );
        assert!(
            command(
                &mut store,
                &r,
                A::Activity {
                    step_id: None,
                    phase: Some(Phase::Testing),
                    text: "Ambiguous task update".into()
                }
            )
            .is_err()
        );
        assert!(
            command(
                &mut store,
                &r,
                A::Activity {
                    step_id: Some("checks".into()),
                    phase: Some(Phase::Authoring),
                    text: "Not a read-only operation".into()
                }
            )
            .is_err()
        );
        r = command(
            &mut store,
            &r,
            A::Activity {
                step_id: Some("checks".into()),
                phase: Some(Phase::Testing),
                text: "Running focused regression checks".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::Activity {
                step_id: Some("author".into()),
                phase: Some(Phase::Authoring),
                text: "Adding repayment validation".into(),
            },
        )
        .unwrap();
        assert_eq!(
            r.progress.execution.tracking.step_activities["checks"].phase,
            Some(Phase::Testing)
        );
        assert_eq!(
            r.progress.execution.tracking.step_activities["author"].phase,
            Some(Phase::Authoring)
        );
        r = command(
            &mut store,
            &r,
            A::SkipStep {
                step_id: "checks".into(),
                skipped: true,
            },
        )
        .unwrap();
        assert_eq!(
            r.progress.execution.tracking.results["checks"].state,
            "active"
        );
        r = command(&mut store, &r, A::Checkpoint).unwrap();
        assert!(r.progress.active_claim.is_none());
        assert!(r.progress.execution.tracking.active_steps.is_empty());
        assert_eq!(
            r.progress.execution.tracking.results["checks"].state,
            "skipped"
        );
        assert_eq!(
            r.progress.execution.tracking.results["author"].state,
            "pending"
        );
        r = command(
            &mut store,
            &r,
            A::SkipStep {
                step_id: "checks".into(),
                skipped: false,
            },
        )
        .unwrap();
        r = store
            .claim_next("parallel", r.progress.progress_revision)
            .unwrap();
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "checks".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "author".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::ReportStep {
                step_id: "author".into(),
                checks: BTreeMap::from([("verified".into(), "passed".into())]),
                diagnostic: None,
            },
        )
        .unwrap();
        assert_eq!(r.progress.execution.tracking.active_steps, vec!["checks"]);
        drop(store);
        let store = WorkflowStore::open(directory.path()).unwrap();
        let r = store.plan("parallel").unwrap();
        assert!(r.progress.execution.tracking.active_steps.is_empty());
        assert_eq!(
            r.progress.execution.tracking.results["author"].state,
            "complete"
        );
        assert_eq!(
            r.progress.execution.tracking.results["checks"].state,
            "pending"
        );
    }

    #[test]
    fn shared_build_selection_and_live_phases_are_durable_and_claim_authoritative() {
        use crate::delivery_protocol::{
            BuildActivityPhase as Phase, BuildControlAction as A, BuildStep,
        };
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let first = store
            .save_plan(build_plan(
                "a",
                "urn:ssw:p:o#a",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        let mut replacement = build_plan("b", "urn:ssw:p:o#a", "sha256:b", BuildPlanState::Ready);
        replacement.manifest.version = SemanticVersion::new(1, 1, 0);
        let b = store.save_plan(replacement).unwrap();
        assert!(store.plan("a").unwrap().suspended);
        assert!(command(&mut store, &first, A::SelectPlan).is_err());
        let mut b = store.claim_next("b", b.progress.progress_revision).unwrap();
        assert_eq!(store.plans().len(), 2);
        assert!(
            store
                .plans()
                .iter()
                .find(|p| p.plan_id == "b")
                .unwrap()
                .is_current
        );
        assert!(
            command(
                &mut store,
                &b,
                A::Activity {
                    step_id: None,
                    phase: Some(Phase::Authoring),
                    text: "Implementing repayment".into()
                }
            )
            .is_err()
        );
        b = command(
            &mut store,
            &b,
            A::PublishSteps {
                steps: vec![BuildStep {
                    id: "repayment".into(),
                    work_item_id: Some("work-one".into()),
                    label: "Connect repayment to settlement finalization".into(),
                    outcome: "Repayment reaches the finalized result".into(),
                    checks: vec!["result".into()],
                    depends_on: vec![],
                    ..Default::default()
                }],
            },
        )
        .unwrap();
        b = command(
            &mut store,
            &b,
            A::StartStep {
                step_id: "repayment".into(),
            },
        )
        .unwrap();
        b = command(
            &mut store,
            &b,
            A::Activity {
                step_id: None,
                phase: Some(Phase::Authoring),
                text: "Connecting repayment to its finalized result".into(),
            },
        )
        .unwrap();
        let reported = b.progress.execution.tracking.activity_updated_at_epoch_ms;
        b = command(&mut store, &b, A::Heartbeat).unwrap();
        assert_eq!(
            b.progress.execution.tracking.activity_updated_at_epoch_ms,
            reported
        );
        assert!(
            command(
                &mut store,
                &b,
                A::Activity {
                    step_id: None,
                    phase: None,
                    text: "Unspecified work".into()
                }
            )
            .is_err()
        );
        b = command(
            &mut store,
            &b,
            A::Activity {
                step_id: None,
                phase: Some(Phase::Testing),
                text: "Running repayment result tests".into(),
            },
        )
        .unwrap();
        assert_eq!(b.progress.execution.tracking.phase, Some(Phase::Testing));
        drop(store);
        let store = WorkflowStore::open(directory.path()).unwrap();
        assert!(
            store
                .plans()
                .iter()
                .find(|p| p.plan_id == "b")
                .unwrap()
                .is_current
        );
        assert_eq!(
            store
                .plan("b")
                .unwrap()
                .progress
                .execution
                .tracking
                .activity
                .as_deref(),
            Some("Running repayment result tests")
        );
        assert_eq!(
            crate::workflow_graph::load_focus(&store.root.join("builds.grafeo"))
                .unwrap()
                .as_deref(),
            Some("b")
        );
    }

    #[test]
    fn unnamed_flow_uses_named_endpoints_not_diagram_identifiers() {
        use crate::schematic_graph::{EntityKind, GraphEntity, GraphRelation};
        let entity = |id: &str, label: &str, name: Option<&str>, kind| GraphEntity {
            id: format!("urn:ssw:p:diagram#{id}"),
            source_id: Some(id.into()),
            kind,
            element_type: "bpmn:SequenceFlow".into(),
            owner_name: "Settlement".into(),
            name: name.map(str::to_owned),
            label: label.into(),
            implementation_status: None,
            development_scope_eligible: true,
            markdown: String::new(),
            implementation_contract_markdown: None,
            implementation_contract: None,
            contract_drift: None,
        };
        let flow = entity("Sui_P2", "Sui_P2", None, EntityKind::DiagramEdge);
        let source = entity(
            "Sui_SettleDebt",
            "Repay birth lien",
            Some("sui.marketplace.Contract#repay"),
            EntityKind::DiagramNode,
        );
        let target = entity(
            "Sui_SettlementEnd",
            "Settlement finalized",
            Some("Settlement finalized"),
            EntityKind::DiagramNode,
        );
        let relations = vec![
            GraphRelation {
                relation_type: "SOURCE".into(),
                source: flow.id.clone(),
                target: source.id.clone(),
            },
            GraphRelation {
                relation_type: "TARGET".into(),
                source: flow.id.clone(),
                target: target.id.clone(),
            },
        ];
        assert_eq!(
            readable_work_label(&flow, &[source, target], &relations),
            "Connect “Repay birth lien” to “Settlement finalized”"
        );
        assert_eq!(
            readable_work_label(&flow, &[], &[]),
            "Clarify the unnamed transition"
        );
    }

    #[test]
    fn switching_plans_preserves_revisions_and_waits_for_safe_checkpoint() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let first = store
            .save_plan(build_plan(
                "first",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        let first = store
            .claim_next("first", first.progress.progress_revision)
            .unwrap();
        let mut other = build_plan(
            "other",
            "urn:ssw:p:o#other",
            "sha256:b",
            BuildPlanState::Ready,
        );
        other.chat = crate::delivery_protocol::BuildChat {
            id: "second-chat".into(),
            name: "Memory service".into(),
        };
        let other = store.save_plan(other).unwrap();
        let other = store
            .claim_next("other", other.progress.progress_revision)
            .unwrap();
        assert!(other.progress.active_claim.is_some());
        assert!(store.plan("first").unwrap().progress.active_claim.is_some());
        assert_eq!(store.plans().iter().filter(|p| p.is_current).count(), 2);
        let mut replacement = build_plan(
            "replacement",
            "urn:ssw:p:o#one",
            "sha256:c",
            BuildPlanState::Ready,
        );
        replacement.manifest.version = SemanticVersion::new(1, 1, 0);
        let replacement = store.save_plan(replacement).unwrap();
        let suspended = store.plan("first").unwrap();
        assert!(suspended.suspended);
        assert!(suspended.progress.execution.pause_requested);
        assert_eq!(suspended.evidence, first.evidence);
        assert!(
            store
                .claim_next("replacement", replacement.progress.progress_revision)
                .is_err()
        );
        assert!(
            command(
                &mut store,
                &first,
                crate::delivery_protocol::BuildControlAction::Heartbeat
            )
            .is_err()
        ); // stale revision
        assert!(
            command(
                &mut store,
                &replacement,
                crate::delivery_protocol::BuildControlAction::BeginFinalization
            )
            .unwrap_err()
            .to_string()
            .contains("Another plan in this chat")
        );
        let paused = command(
            &mut store,
            &suspended,
            crate::delivery_protocol::BuildControlAction::Checkpoint,
        )
        .unwrap();
        assert!(paused.progress.active_claim.is_none());
        let replacement = store
            .claim_next("replacement", replacement.progress.progress_revision)
            .unwrap();
        assert!(replacement.progress.active_claim.is_some());
        assert!(store.plan("other").unwrap().progress.active_claim.is_some());
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        assert_eq!(store.plans().len(), 3);
        assert!(store.plan("first").unwrap().suspended);
        assert!(
            store
                .plans()
                .iter()
                .find(|p| p.plan_id == "other")
                .unwrap()
                .is_current
        );
        store
            .mark_plan_stale("replacement", "design changed")
            .unwrap();
        assert_eq!(
            store.plan("replacement").unwrap().progress.state,
            BuildPlanState::Stale
        );
        drop(store);
        let store = WorkflowStore::open(directory.path()).unwrap();
        assert!(
            matches!(store.version_decision("urn:ssw:p:o#one", "sha256:d", Some(SemanticBump::Fix), Some(&SemanticVersion::new(1,1,0))).unwrap(), VersionDecision::Create(v) if v==SemanticVersion::new(1,1,1))
        );
        assert!(store.plan("first").unwrap().suspended);
    }

    #[test]
    fn migration_does_not_resurrect_old_ready_plan_when_latest_is_complete() {
        let directory = fixture();
        let store = WorkflowStore::open(directory.path()).unwrap();
        let old = build_plan(
            "old-ready",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        let mut newest = build_plan(
            "new-complete",
            "urn:ssw:p:o#one",
            "sha256:b",
            BuildPlanState::Complete,
        );
        newest.manifest.version = SemanticVersion::new(2, 0, 0);
        crate::workflow_graph::save(
            &store.root.join("builds.grafeo"),
            &BTreeMap::from([("old-ready".into(), old), ("new-complete".into(), newest)]),
        )
        .unwrap();
        drop(store);
        let store = WorkflowStore::open(directory.path()).unwrap();
        assert_eq!(store.plans().len(), 2);
        assert!(store.plans().iter().all(|p| !p.is_current));
        assert_eq!(
            store.build_versions["urn:ssw:p:o#one"],
            SemanticVersion::new(2, 0, 0)
        );
        drop(store);
        assert!(
            WorkflowStore::open(directory.path())
                .unwrap()
                .plans()
                .iter()
                .all(|p| !p.is_current)
        );
    }

    #[test]
    fn retains_saved_terminal_plans_without_replacing_active_work() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        store
            .save_plan(build_plan(
                "plan-open",
                "urn:ssw:p:o#open",
                "sha256:open",
                BuildPlanState::Ready,
            ))
            .unwrap();
        for index in 0..51 {
            store
                .save_plan(build_plan(
                    &format!("plan-terminal-{index:02}"),
                    &format!("urn:ssw:p:o#terminal-{index}"),
                    &format!("sha256:{index}"),
                    BuildPlanState::Complete,
                ))
                .unwrap();
        }
        assert_eq!(
            store
                .builds
                .values()
                .filter(|record| record.progress.state.terminal())
                .count(),
            51
        );
        assert!(store.builds.contains_key("plan-open"));
        assert!(
            store
                .plans()
                .iter()
                .find(|p| p.plan_id == "plan-open")
                .unwrap()
                .is_current
        );
        assert_eq!(store.build_versions.len(), 52);
    }

    async fn activate_test_plan(
        runtime: &ProjectRuntime,
        mut record: BuildPlanRecord,
    ) -> BuildPlanRecord {
        use crate::delivery_protocol::{BuildControlAction, BuildControlRequest};
        for item in record.manifest.work_items.clone() {
            record = runtime
                .control_build_plan(BuildControlRequest {
                    plan_id: record.manifest.plan_id.clone(),
                    expected_progress_revision: record.progress.progress_revision,
                    claim_token: None,
                    action: BuildControlAction::SetEnabled {
                        work_item_id: item.work_item_id,
                        enabled: true,
                    },
                })
                .await
                .unwrap();
        }
        runtime
            .control_build_plan(BuildControlRequest {
                plan_id: record.manifest.plan_id.clone(),
                expected_progress_revision: record.progress.progress_revision,
                claim_token: None,
                action: BuildControlAction::Resume,
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn new_plan_is_durably_disabled_until_selection_and_activation() {
        use crate::delivery_protocol::{BuildControlAction, BuildControlRequest};
        let directory = planning_fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let summary = runtime.graph.summary().await;
        let request = CreateBuildPlanRequest {
            chat: Default::default(),
            protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
            project_id: summary.project_id,
            diagram_path: "main.cmmn".into(),
            selected_entity_ref: Some("Checkout".into()),
            expected_source_manifest_revision: summary.source_manifest_revision,
            expected_graph_revision: summary.revision,
            semantic_bump: None,
            expected_prior_version: None,
        };
        let draft = runtime.create_build_plan(request.clone()).await.unwrap();
        assert!(draft.manifest.work_items.len() > 1);
        assert!(draft.progress.execution.paused);
        assert!(
            draft
                .manifest
                .work_items
                .iter()
                .all(|item| !draft.task_enabled(&item.work_item_id))
        );
        assert!(
            runtime
                .claim_next_build_item(&draft.manifest.plan_id, draft.progress.progress_revision)
                .await
                .is_err()
        );
        assert_eq!(runtime.create_build_plan(request).await.unwrap(), draft);
        let recovered = WorkflowStore::open(directory.path())
            .unwrap()
            .plan(&draft.manifest.plan_id)
            .unwrap();
        assert_eq!(recovered.progress.execution, draft.progress.execution);
        let selected = draft
            .manifest
            .work_items
            .iter()
            .find(|item| item.depends_on.is_empty())
            .unwrap()
            .work_item_id
            .clone();
        let enabled = runtime
            .control_build_plan(BuildControlRequest {
                plan_id: draft.manifest.plan_id.clone(),
                expected_progress_revision: draft.progress.progress_revision,
                claim_token: None,
                action: BuildControlAction::SetEnabled {
                    work_item_id: selected.clone(),
                    enabled: true,
                },
            })
            .await
            .unwrap();
        assert!(
            runtime
                .claim_next_build_item(
                    &enabled.manifest.plan_id,
                    enabled.progress.progress_revision
                )
                .await
                .is_err()
        );
        let active = runtime
            .control_build_plan(BuildControlRequest {
                plan_id: enabled.manifest.plan_id.clone(),
                expected_progress_revision: enabled.progress.progress_revision,
                claim_token: None,
                action: BuildControlAction::Resume,
            })
            .await
            .unwrap();
        let claimed = runtime
            .claim_next_build_item(&active.manifest.plan_id, active.progress.progress_revision)
            .await
            .unwrap();
        assert_eq!(
            claimed.progress.active_claim.as_ref().unwrap().work_item_id,
            selected
        );
        assert!(
            claimed
                .manifest
                .work_items
                .iter()
                .filter(|item| item.work_item_id != selected)
                .all(|item| !claimed.task_enabled(&item.work_item_id))
        );
    }

    #[tokio::test]
    async fn nested_marketd_plan_matches_play_and_provides_build_context() {
        let directory = crate::schematic_graph::hierarchical_fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let summary = runtime.graph.summary().await;
        let candidates = runtime
            .graph
            .resolve_plan_intent(
                "plan the implementation of the marketd service in the cybling.storage package",
                8,
            )
            .await
            .unwrap();
        assert_eq!(candidates[0].entity.source_id.as_deref(), Some("Marketd"));
        assert!(candidates[0].score > candidates[1].score + 100);
        let request = CreateBuildPlanRequest {
            chat: Default::default(),
            protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
            project_id: summary.project_id.clone(),
            diagram_path: "cybling/storage/main.cmmn".into(),
            selected_entity_ref: Some("Marketd".into()),
            expected_source_manifest_revision: summary.source_manifest_revision.clone(),
            expected_graph_revision: summary.revision.clone(),
            semantic_bump: None,
            expected_prior_version: None,
        };
        let play = runtime.create_build_plan(request.clone()).await.unwrap();
        let conversational = runtime
            .create_build_plan_for_scope(request, candidates[0].entity.id.clone())
            .await
            .unwrap();
        assert_eq!(play.manifest.plan_id, conversational.manifest.plan_id);
        assert!(
            play.manifest
                .work_items
                .iter()
                .any(|item| item.entity_ref.ends_with("#IndexWork"))
        );
        assert!(
            !play
                .manifest
                .work_items
                .iter()
                .any(|item| item.entity_ref.ends_with("#OtherMarketd")
                    || item.entity_ref.ends_with("#Locked"))
        );
        let play = activate_test_plan(&runtime, play).await;
        runtime
            .claim_next_build_item(&play.manifest.plan_id, play.progress.progress_revision)
            .await
            .unwrap();
        let context = runtime
            .build_item_context(&play.manifest.plan_id)
            .await
            .unwrap();
        assert!(!context.entities.is_empty());
        assert_eq!(context.retrieval_mode, summary.retrieval_mode);
        assert_eq!(context.vector_ready, summary.vector_ready);
        let expected = runtime
            .graph
            .build_semantic_context(
                &context.focused_item.entity_ref,
                &context.graph_revision,
                &context.context_refs.iter().cloned().collect(),
            )
            .await
            .unwrap();
        assert_eq!(
            context
                .semantic_context
                .iter()
                .map(|entity| &entity.entity_ref)
                .collect::<Vec<_>>(),
            expected
                .0
                .iter()
                .map(|entity| &entity.id)
                .collect::<Vec<_>>()
        );
        let scope_before = runtime
            .graph
            .plan_scope(&play.manifest.scope_ref)
            .await
            .unwrap();
        crate::schematic_graph::backfill_name_embeddings(
            directory.path(),
            LoadOptions::deterministic_test(),
        )
        .await
        .unwrap();
        let reloaded = crate::schematic_graph::load_schematic_graph(
            directory.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        assert_eq!(
            scope_before.scope_contract_revision,
            reloaded
                .plan_scope(&play.manifest.scope_ref)
                .unwrap()
                .scope_contract_revision
        );
        let source = directory
            .path()
            .join("schematics/cybling/storage/Index/main.bpmn");
        let xml = fs::read_to_string(&source)
            .unwrap()
            .replace("Index stored market data", "Store quotes");
        fs::write(&source, xml).unwrap();
        let changed = crate::schematic_graph::load_schematic_graph(
            directory.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        assert_ne!(
            scope_before.scope_contract_revision,
            changed
                .plan_scope(&play.manifest.scope_ref)
                .unwrap()
                .scope_contract_revision
        );
    }

    #[tokio::test]
    async fn task_groups_anchor_descendants_and_isolate_sibling_context() {
        let directory = crate::schematic_graph::hierarchical_fixture();
        let graph = crate::schematic_graph::load_schematic_graph(
            directory.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        let scope = graph.plan_scope(&graph.summary.root_id).unwrap();
        let items = build_work_items(&scope);
        let groups = build_task_groups(&scope, &items);
        let index = items
            .iter()
            .find(|item| item.entity_ref.ends_with("#IndexWork"))
            .unwrap();
        let other = items
            .iter()
            .find(|item| item.entity_ref.ends_with("#OtherMarketd"))
            .unwrap();
        let local = groups
            .iter()
            .find(|group| group.work_item_ids.contains(&index.work_item_id))
            .unwrap();
        let sibling = groups
            .iter()
            .find(|group| group.work_item_ids.contains(&other.work_item_id))
            .unwrap();
        assert_ne!(local.anchor_ref, scope.root.id);
        assert_ne!(local.anchor_ref, sibling.anchor_ref);
        assert!(!index.context_refs.contains(&other.entity_ref));
        assert!(!local.context_refs.contains(&other.entity_ref));
        assert_eq!(
            groups
                .iter()
                .map(|group| group.work_item_ids.len())
                .sum::<usize>(),
            items.len()
        );
    }

    #[tokio::test]
    async fn play_and_natural_scope_share_one_plan_and_build_sequentially() {
        let directory = planning_fixture();
        let authored_before = fs::read(directory.path().join("schematics/main.cmmn")).unwrap();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let summary = runtime.graph.summary().await;
        let request = CreateBuildPlanRequest {
            chat: Default::default(),
            protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
            project_id: "runtime-project".into(),
            diagram_path: "main.cmmn".into(),
            selected_entity_ref: Some("Checkout".into()),
            expected_source_manifest_revision: summary.source_manifest_revision.clone(),
            expected_graph_revision: summary.revision.clone(),
            semantic_bump: None,
            expected_prior_version: None,
        };
        let browser = runtime.create_build_plan(request.clone()).await.unwrap();
        assert_eq!(browser.manifest.version, SemanticVersion::new(1, 0, 0));
        assert_eq!(browser.manifest.work_items.len(), 2);
        assert!(
            !browser
                .manifest
                .excluded_refs
                .iter()
                .any(|id| id.ends_with("#Archive"))
        );
        let resolved = runtime
            .graph
            .resolve_plan_intent("Checkout", 5)
            .await
            .unwrap();
        let conversational = runtime
            .create_build_plan_for_scope(request, resolved[0].entity.id.clone())
            .await
            .unwrap();
        assert_eq!(browser.manifest.plan_id, conversational.manifest.plan_id);

        let mut record = activate_test_plan(&runtime, browser).await;
        while record
            .progress
            .work_item_states
            .values()
            .any(|state| *state != BuildWorkItemState::Complete)
        {
            record = runtime
                .claim_next_build_item(&record.manifest.plan_id, record.progress.progress_revision)
                .await
                .unwrap();
            let context = runtime
                .build_item_context(&record.manifest.plan_id)
                .await
                .unwrap();
            assert!(!context.entities.is_empty());
            record = runtime
                .record_build_item(
                    crate::delivery_protocol::BuildPlanCompletion {
                        plan_id: record.manifest.plan_id.clone(),
                        expected_progress_revision: record.progress.progress_revision,
                        claim_token: context.claim.claim_token,
                        evidence: crate::delivery_protocol::BuildWorkItemEvidence {
                            work_item_id: context.focused_item.work_item_id,
                            changed_paths: vec!["src/checkout.rs".into()],
                            physical_effects: vec!["implementation: checkout".into()],
                            checks: BTreeMap::from([
                                ("baseline".into(), "passed".into()),
                                ("test".into(), "passed".into()),
                            ]),
                            diagnostic: None,
                        },
                    },
                    true,
                )
                .await
                .unwrap();
        }
        let complete = runtime
            .complete_build_plan(CompleteBuildPlanRequest {
                plan_id: record.manifest.plan_id.clone(),
                expected_progress_revision: record.progress.progress_revision,
                checks: BTreeMap::from([
                    ("baseline".into(), "passed".into()),
                    ("integration".into(), "passed".into()),
                ]),
            })
            .await
            .unwrap();
        assert_eq!(complete.progress.state, BuildPlanState::Complete);
        assert_eq!(
            fs::read(directory.path().join("schematics/main.cmmn")).unwrap(),
            String::from_utf8(authored_before)
                .unwrap()
                .replace(
                    "ssw:implementationStatus=\"modify\"",
                    "ssw:implementationStatus=\"locked\""
                )
                .as_bytes()
        );
        let restored =
            crate::workflow_graph::load(&runtime.workflows.lock().await.root.join("builds.grafeo"))
                .unwrap()
                .unwrap();
        assert_eq!(
            restored[&complete.manifest.plan_id].progress.state,
            BuildPlanState::Complete
        );
        assert_eq!(
            runtime
                .build_plan(&complete.manifest.plan_id)
                .await
                .unwrap()
                .progress
                .state,
            BuildPlanState::Complete
        );
        let versions = crate::workflow_graph::load_versions(
            &runtime.workflows.lock().await.root.join("builds.grafeo"),
        )
        .unwrap();
        assert_eq!(
            versions[&complete.manifest.scope_ref],
            complete.manifest.version
        );
    }

    #[tokio::test]
    async fn build_authority_tracks_the_selected_function_instead_of_the_whole_graph() {
        let directory = planning_fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let summary = runtime.graph.summary().await;
        let record = runtime
            .create_build_plan(CreateBuildPlanRequest {
                chat: Default::default(),
                protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                project_id: "runtime-project".into(),
                diagram_path: "main.cmmn".into(),
                selected_entity_ref: Some("Checkout".into()),
                expected_source_manifest_revision: summary.source_manifest_revision,
                expected_graph_revision: summary.revision,
                semantic_bump: None,
                expected_prior_version: None,
            })
            .await
            .unwrap();
        let record = activate_test_plan(&runtime, record).await;
        assert!(
            record
                .manifest
                .work_items
                .iter()
                .map(|item| item.entity_ref.as_str())
                .chain(record.manifest.context_refs.iter().map(String::as_str))
                .chain(record.manifest.excluded_refs.iter().map(String::as_str))
                .all(|entity_ref| !entity_ref.ends_with("#Archive"))
        );

        fs::write(
            directory.path().join("schematics/main.cmmn"),
            r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop" ssw:lifecycleVersion="live-1"><cmmn:task id="Checkout" name="Checkout" ssw:implementationStatus="modify"/><cmmn:task id="Archive" name="Document the next function" ssw:implementationStatus="locked"/></cmmn:definitions>"#,
        )
        .unwrap();
        runtime
            .graph
            .notify_document_changed(
                "main.cmmn",
                crate::schematic_mcp::DocumentChangeKind::Replaced,
            )
            .await;
        wait_for_graph_refresh(&runtime).await;
        assert_ne!(
            runtime.graph.summary().await.revision,
            record.manifest.graph_revision
        );

        let active = runtime
            .claim_next_build_item(&record.manifest.plan_id, record.progress.progress_revision)
            .await
            .unwrap();
        runtime
            .build_item_context(&active.manifest.plan_id)
            .await
            .unwrap();

        fs::write(
            directory.path().join("schematics/main.cmmn"),
            r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop" ssw:lifecycleVersion="live-1"><cmmn:task id="Checkout" name="Checkout" ssw:implementationStatus="new"/><cmmn:task id="Archive" name="Document the next function" ssw:implementationStatus="locked"/></cmmn:definitions>"#,
        )
        .unwrap();
        runtime
            .graph
            .notify_document_changed(
                "main.cmmn",
                crate::schematic_mcp::DocumentChangeKind::Replaced,
            )
            .await;
        wait_for_graph_refresh(&runtime).await;

        let error = runtime
            .build_item_context(&active.manifest.plan_id)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("selected build scope changed"));
        assert_eq!(
            runtime
                .build_plan(&active.manifest.plan_id)
                .await
                .unwrap()
                .progress
                .state,
            BuildPlanState::Stale
        );
    }

    #[tokio::test]
    async fn open_node_evaluates_without_permission_or_blanket_contract_gate() {
        use crate::live_sessions::Command;
        let directory = planning_fixture();
        let path = directory.path().join("schematics/main.cmmn");
        let xml = fs::read_to_string(&path)
            .unwrap()
            .replace("modify", "open")
            .replace("locked", "closed");
        fs::write(path, xml).unwrap();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let state = runtime.live_state().await.unwrap();
        let node = state
            .nodes
            .values()
            .find(|n| n.input.source_id == "Checkout")
            .unwrap();
        let node_ref = node.input.id.clone();
        let started = runtime
            .live_command(Command::Start {
                chat_id: "chat".into(),
                name: "Checkout".into(),
                scope_ref: node_ref.clone(),
            })
            .await
            .unwrap();
        let id = started["sessionId"].as_str().unwrap().to_string();
        runtime
            .live_command(Command::RegisterWorker {
                worker_id: "native".into(),
                provider: "codex".into(),
                capacity: 1,
                remote: true,
            })
            .await
            .unwrap();
        let claim = runtime
            .live_command(Command::Claim {
                session_id: id.clone(),
                worker_id: "native".into(),
                task_id: None,
                scope_ref: None,
            })
            .await
            .unwrap();
        let task = claim["task"]["id"].as_str().unwrap().to_string();
        let attempt = claim["task"]["attempt"]["id"].as_str().unwrap().to_string();
        runtime
            .live_command(Command::Activity {
                session_id: id.clone(),
                task_id: task.clone(),
                attempt_id: attempt.clone(),
                phase: "evaluating".into(),
                message: "Checking the documented behavior".into(),
            })
            .await
            .unwrap();
        runtime
            .live_command(Command::Result {
                session_id: id.clone(),
                task_id: task,
                attempt_id: attempt,
                outcome: "satisfied".into(),
                summary: "Documented behavior is already running".into(),
                checks: vec!["focused runtime behavior observed".into()],
                changed_paths: vec![],
            })
            .await
            .unwrap();
        assert_eq!(
            runtime.live_state().await.unwrap().nodes[&node_ref].status,
            crate::live_sessions::NodeStatus::Closed
        );
        assert!(
            !directory
                .path()
                .join("schematics/docs/Checkout-contract.md")
                .exists()
        );
    }

    fn session(runtime: &ProjectRuntime, id: &str) -> BrowserSession {
        BrowserSession {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            session_id: id.into(),
            daemon_generation: runtime.generation.to_string(),
            active_diagram: Some("main.cmmn".into()),
            selected_entity_refs: vec![],
            documents: BTreeMap::new(),
            dirty_documents: vec![],
            last_event_id: 0,
            heartbeat_epoch_ms: now_epoch_ms(),
        }
    }

    #[test]
    fn durable_workflows_recover_and_exclude_sensitive_fields() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut record = proposal("one");
        store.submit(record.clone()).unwrap();
        record.state = ProposalState::Applying;
        record.state_revision = 3;
        atomic_json(&store.proposal_path("one"), &record).unwrap();
        drop(store);
        let store = WorkflowStore::open(directory.path()).unwrap();
        assert_eq!(
            store.proposal("one").unwrap().state,
            ProposalState::RolledBack
        );
        let persisted =
            fs::read_to_string(workflow_root(directory.path()).join("proposals/one.json")).unwrap();
        for forbidden in [
            "apiKey",
            "accessToken",
            "chatTranscript",
            "requirementCorpus",
        ] {
            assert!(!persisted.contains(forbidden));
        }
        assert!(store.current_interview().is_none());
        assert!(store.current_proposal_summary().is_none());
    }

    #[test]
    fn current_workflow_accessors_return_bounded_resumable_state() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let interview = InterviewRecord {
            protocol_version: DAEMON_PROTOCOL_VERSION.into(),
            interview_id: "interview".into(),
            project_id: "runtime-project".into(),
            active_diagram: "main.cmmn".into(),
            source_revisions: BTreeMap::new(),
            decisions: BTreeMap::from([("goal".into(), "Model orders".into())]),
            unresolved: vec!["recovery".into()],
            updated_at_epoch_ms: now_epoch_ms(),
        };
        store.save_interview(interview.clone()).unwrap();
        store.submit(proposal("one")).unwrap();
        assert_eq!(store.current_interview(), Some(interview));
        let summary = store.current_proposal_summary().unwrap();
        assert_eq!(summary.proposal_id, "one");
        assert_eq!(summary.summary, "Add work");
        let encoded = serde_json::to_string(&summary).unwrap();
        assert!(!encoded.contains("operations"));
        assert!(!encoded.contains("add_plan_item"));
    }

    #[test]
    fn proposal_transitions_are_compare_and_swap_and_browser_approval_only() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        store.submit(proposal("one")).unwrap();
        assert!(
            store
                .transition(&ProposalDecision {
                    protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                    proposal_id: "one".into(),
                    expected_state_revision: 0,
                    session_id: Some("browser".into()),
                    kind: ProposalDecisionKind::Approve,
                    diagnostic: None
                })
                .is_err()
        );
        let approved = store
            .transition(&ProposalDecision {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                proposal_id: "one".into(),
                expected_state_revision: 1,
                session_id: Some("browser".into()),
                kind: ProposalDecisionKind::Approve,
                diagnostic: None,
            })
            .unwrap();
        assert_eq!(approved.state, ProposalState::Approved);
        assert!(
            store
                .transition(&ProposalDecision {
                    protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                    proposal_id: "one".into(),
                    expected_state_revision: 2,
                    session_id: Some("browser".into()),
                    kind: ProposalDecisionKind::Reject,
                    diagnostic: None
                })
                .is_err()
        );
    }

    #[test]
    fn ownership_is_single_instance_and_stale_metadata_is_reclaimed() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let discovery = runtime.discovery("http://127.0.0.1:1".into(), 2);
        let owner = DaemonOwnership::acquire(directory.path(), &discovery).unwrap();
        assert!(DaemonOwnership::acquire(directory.path(), &discovery).is_err());
        drop(owner);
        assert!(
            DaemonOwnership::discovery(directory.path())
                .unwrap()
                .is_none()
        );
        let run = directory.path().join(".ss/run");
        fs::create_dir_all(&run).unwrap();
        let mut stale = discovery;
        stale.pid = u32::MAX;
        atomic_json(&run.join("daemon.json"), &stale).unwrap();
        fs::write(run.join("daemon.lock"), &stale.generation).unwrap();
        let before_discovery = fs::read(run.join("daemon.json")).unwrap();
        let before_lock = fs::read(run.join("daemon.lock")).unwrap();
        assert!(
            !DaemonOwnership::reclaim_stale_with(directory.path(), |_| {
                ProcessObservation::Unobservable
            })
            .unwrap()
        );
        assert_eq!(fs::read(run.join("daemon.json")).unwrap(), before_discovery);
        assert_eq!(fs::read(run.join("daemon.lock")).unwrap(), before_lock);
        assert!(DaemonOwnership::acquire(directory.path(), &stale).is_err());
        assert!(DaemonOwnership::reclaim_stale(directory.path()).unwrap());
        assert!(!run.join("daemon.json").exists());
        assert!(!run.join("daemon.lock").exists());
    }

    #[test]
    fn stale_reclamation_rechecks_generation_before_delete() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let run = directory.path().join(".ss/run");
        fs::create_dir_all(&run).unwrap();
        let mut stale = runtime.discovery("http://127.0.0.1:1".into(), 2);
        stale.pid = u32::MAX;
        atomic_json(&run.join("daemon.json"), &stale).unwrap();
        fs::write(run.join("daemon.lock"), &stale.generation).unwrap();
        let mut replacement = stale.clone();
        replacement.generation = "replacement-generation".into();
        replacement.pid = std::process::id();
        assert!(
            !DaemonOwnership::reclaim_stale_with(directory.path(), |_| {
                atomic_json(&run.join("daemon.json"), &replacement).unwrap();
                fs::write(run.join("daemon.lock"), &replacement.generation).unwrap();
                ProcessObservation::Missing
            })
            .unwrap()
        );
        assert_eq!(
            DaemonOwnership::discovery(directory.path())
                .unwrap()
                .unwrap()
                .generation,
            replacement.generation
        );
        assert_eq!(
            fs::read_to_string(run.join("daemon.lock")).unwrap(),
            replacement.generation
        );
    }

    #[test]
    fn concurrent_reclamation_cannot_delete_new_owner() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let run = directory.path().join(".ss/run");
        fs::create_dir_all(&run).unwrap();
        let mut stale = runtime.discovery("http://127.0.0.1:1".into(), 2);
        stale.pid = u32::MAX;
        atomic_json(&run.join("daemon.json"), &stale).unwrap();
        fs::write(run.join("daemon.lock"), &stale.generation).unwrap();
        let mut replacement = stale.clone();
        replacement.generation = "concurrent-replacement".into();
        replacement.pid = std::process::id();
        let project = directory.path().to_path_buf();
        let reclaim_project = project.clone();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let reclaim = std::thread::spawn(move || {
            DaemonOwnership::reclaim_stale_with(&reclaim_project, |_| {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                ProcessObservation::Missing
            })
        });
        entered_rx.recv().unwrap();
        let acquire_project = project.clone();
        let acquire =
            std::thread::spawn(move || DaemonOwnership::acquire(&acquire_project, &replacement));
        release_tx.send(()).unwrap();
        assert!(reclaim.join().unwrap().unwrap());
        let owner = acquire.join().unwrap().unwrap();
        assert_eq!(
            DaemonOwnership::discovery(&project)
                .unwrap()
                .unwrap()
                .generation,
            "concurrent-replacement"
        );
        assert_eq!(
            fs::read_to_string(run.join("daemon.lock")).unwrap(),
            "concurrent-replacement"
        );
        drop(owner);
    }

    #[test]
    fn browser_base_url_is_loopback_and_set_once() {
        let directory = fixture();
        let launcher = Arc::new(RecordingLauncher::default());
        let runtime = ProjectRuntime::load_with_browser_launcher(
            directory.path(),
            LoadOptions::deterministic_test(),
            launcher,
        )
        .unwrap();
        assert!(runtime.request_browser_open().is_err());
        assert!(
            runtime
                .set_browser_base_url("https://example.com".into())
                .is_err()
        );
        runtime
            .set_browser_base_url("http://127.0.0.1:4321/".into())
            .unwrap();
        assert!(
            runtime
                .set_browser_base_url("http://127.0.0.1:4322".into())
                .is_err()
        );
    }

    #[tokio::test]
    async fn workspace_entry_reuses_opens_expires_and_redacts_browser_state() {
        let directory = fixture();
        let launcher = Arc::new(RecordingLauncher::default());
        let runtime = ProjectRuntime::load_with_browser_launcher(
            directory.path(),
            LoadOptions::deterministic_test(),
            launcher.clone(),
        )
        .unwrap();
        runtime
            .set_browser_base_url("http://127.0.0.1:4321".into())
            .unwrap();
        runtime
            .register_session(session(&runtime, "connected"))
            .await
            .unwrap();
        let connected = runtime
            .workspace_snapshot(std::time::Duration::from_millis(1))
            .await
            .unwrap();
        assert_eq!(
            connected.launch_state,
            WorkspaceLaunchState::AlreadyConnected
        );
        assert_eq!(connected.active_diagram.as_deref(), Some("main.cmmn"));
        assert!(launcher.targets.lock().unwrap().is_empty());

        let mut stale = session(&runtime, "stale");
        stale.heartbeat_epoch_ms = 0;
        runtime.register_session(stale).await.unwrap();
        let opening = runtime
            .workspace_snapshot(std::time::Duration::from_millis(1))
            .await
            .unwrap();
        assert_eq!(opening.launch_state, WorkspaceLaunchState::OpenRequested);
        assert!(opening.active_diagram.is_none());
        let targets = launcher.targets.lock().unwrap();
        assert_eq!(targets.len(), 1);
        assert!(!targets[0].contains("daemonToken="));
        let encoded = serde_json::to_string(&opening).unwrap();
        assert!(!encoded.contains(runtime.token.as_str()));
        assert!(!encoded.contains("http://"));
        assert!(
            runtime
                .authenticate(
                    "wrong",
                    runtime.project_id.as_str(),
                    runtime.generation.as_str()
                )
                .is_ok()
        );
    }

    #[tokio::test]
    async fn workspace_entry_reports_connected_after_open_and_safe_failure() {
        let directory = fixture();
        let launcher = Arc::new(RecordingLauncher::default());
        let runtime = ProjectRuntime::load_with_browser_launcher(
            directory.path(),
            LoadOptions::deterministic_test(),
            launcher.clone(),
        )
        .unwrap();
        runtime
            .set_browser_base_url("http://127.0.0.1:4321".into())
            .unwrap();
        let registering = runtime.clone();
        let observed = launcher.clone();
        tokio::spawn(async move {
            while observed.targets.lock().unwrap().is_empty() {
                tokio::task::yield_now().await;
            }
            registering
                .register_session(session(&registering, "opened"))
                .await
                .unwrap();
        });
        let opened = runtime
            .workspace_snapshot(std::time::Duration::from_millis(500))
            .await
            .unwrap();
        assert_eq!(
            opened.launch_state,
            WorkspaceLaunchState::OpenedAndConnected
        );

        let failed_launcher = Arc::new(RecordingLauncher {
            targets: std::sync::Mutex::new(vec![]),
            fail: true,
        });
        let failed_runtime = ProjectRuntime::load_with_browser_launcher(
            directory.path(),
            LoadOptions::deterministic_test(),
            failed_launcher,
        )
        .unwrap();
        failed_runtime
            .set_browser_base_url("http://127.0.0.1:9876".into())
            .unwrap();
        let failed = failed_runtime
            .workspace_snapshot(std::time::Duration::from_millis(1))
            .await
            .unwrap();
        assert_eq!(failed.launch_state, WorkspaceLaunchState::Failed);
        let encoded = serde_json::to_string(&failed).unwrap();
        assert!(!encoded.contains("sensitive launcher failure"));
        assert!(!encoded.contains(failed_runtime.token.as_str()));
    }

    #[tokio::test]
    async fn pending_proposals_conflict_when_their_saved_targets_disappear() {
        let directory = fixture();
        let path = directory.path().join("schematics/main.cmmn");
        let original = r#"<definitions><humanTask id="Task_1"/></definitions>"#;
        fs::write(&path, original).unwrap();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        runtime
            .register_session(session(&runtime, "one"))
            .await
            .unwrap();

        let mut proposal = proposal("stale-rename");
        proposal.source_revisions.insert(
            "main.cmmn".into(),
            crate::content_revision(original.as_bytes()),
        );
        proposal.operations = vec![serde_json::json!({
            "type": "update_node_label", "diagramPath": "main.cmmn", "nodeId": "Task_1", "label": "Renamed"
        })];
        let submitted = runtime.submit_proposal(proposal.clone()).await.unwrap();

        let updated = r#"<definitions><humanTask id="Task_2"/></definitions>"#;
        fs::write(&path, updated).unwrap();
        let approval = runtime
            .decide(ProposalDecision {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                proposal_id: submitted.proposal_id.clone(),
                expected_state_revision: submitted.state_revision,
                session_id: Some("one".into()),
                kind: ProposalDecisionKind::Approve,
                diagnostic: None,
            })
            .await
            .unwrap_err();
        assert!(
            approval
                .to_string()
                .contains("proposal source revision is stale for main.cmmn")
        );

        let conflicted = runtime
            .proposal(&submitted.proposal_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(conflicted.state, ProposalState::Conflicted);
        assert_eq!(conflicted.state_revision, submitted.state_revision + 1);

        proposal.proposal_id = "replacement".into();
        proposal.source_revisions.insert(
            "main.cmmn".into(),
            crate::content_revision(updated.as_bytes()),
        );
        proposal.operations[0]["nodeId"] = "Task_2".into();
        assert_eq!(
            runtime.submit_proposal(proposal).await.unwrap().state,
            ProposalState::AwaitingReview
        );
    }

    #[tokio::test]
    async fn runtime_validates_sources_and_uses_the_current_browser() {
        let directory = fixture();
        let xml = r#"<cmmn:definitions xmlns:cmmn="http://www.omg.org/spec/CMMN/20151109/MODEL"><cmmn:case id="Case_1"><cmmn:casePlanModel id="Model_1"><cmmn:planItem id="Task_1" definitionRef="TaskDefinition"/><cmmn:humanTask id="TaskDefinition"/></cmmn:casePlanModel></cmmn:case></cmmn:definitions>"#;
        fs::write(directory.path().join("schematics/main.cmmn"), xml).unwrap();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        runtime
            .register_session(session(&runtime, "one"))
            .await
            .unwrap();
        let mut record = proposal("leased");
        record.source_revisions.insert(
            "main.cmmn".into(),
            format!("sha256:{:x}", Sha256::digest(xml.as_bytes())),
        );
        for (operation, diagnostic) in [
            (
                Some(serde_json::json!({
                    "type": "update_node_label", "diagramPath": "main.cmmn", "nodeId": "task_1", "label": "Work"
                })),
                "Use the exact case-sensitive diagram ID: Task_1",
            ),
            (
                Some(serde_json::json!({
                    "type": "update_node_name", "diagramPath": "main.cmmn", "nodeId": "Task_1", "name": "sales#ProcessOrder"
                })),
                "task or event Name must use lowerCamelCase",
            ),
            (
                Some(serde_json::json!({
                    "type": "update_node_name", "diagramPath": "main.cmmn", "name": "sales#processOrder"
                })),
                "missing required field nodeId",
            ),
            (None, "at least one edit operation"),
        ] {
            let mut invalid = record.clone();
            invalid.operations = operation.into_iter().collect();
            let error = runtime.submit_proposal(invalid).await.unwrap_err();
            assert!(error.to_string().contains(diagnostic), "{error}");
            assert!(runtime.proposal("leased").await.unwrap().is_none());
        }
        record.operations = vec![serde_json::json!({
            "type": "update_node_name", "diagramPath": "main.cmmn", "nodeId": "Task_1", "name": "sales#processOrder"
        })];
        let submitted = runtime.submit_proposal(record).await.unwrap();
        let approved = runtime
            .decide(ProposalDecision {
                protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                proposal_id: submitted.proposal_id.clone(),
                expected_state_revision: submitted.state_revision,
                session_id: Some("one".into()),
                kind: ProposalDecisionKind::Approve,
                diagnostic: None,
            })
            .await
            .unwrap();
        assert!(
            runtime
                .decide(ProposalDecision {
                    protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                    proposal_id: approved.proposal_id.clone(),
                    expected_state_revision: approved.state_revision,
                    session_id: Some("other".into()),
                    kind: ProposalDecisionKind::Applied,
                    diagnostic: None
                })
                .await
                .is_err()
        );
        assert_eq!(
            runtime
                .decide(ProposalDecision {
                    protocol_version: DAEMON_PROTOCOL_VERSION.into(),
                    proposal_id: approved.proposal_id,
                    expected_state_revision: approved.state_revision,
                    session_id: Some("one".into()),
                    kind: ProposalDecisionKind::Applied,
                    diagnostic: None
                })
                .await
                .unwrap()
                .state,
            ProposalState::Applying
        );
    }

    #[tokio::test]
    async fn play_request_is_revision_bound_and_drives_one_build() {
        let directory = fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        let revision = format!("sha256:{:x}", Sha256::digest(b"<definitions/>"));
        let ready = runtime
            .request_build("main.cmmn".into(), revision, Some("Task_1".into()))
            .await
            .unwrap();
        assert_eq!(ready.state, BuildState::Ready);
        let building = runtime
            .update_build(BuildUpdate {
                request_id: ready.request_id.clone(),
                expected_request_revision: ready.request_revision,
                state: BuildState::Building,
                changed_paths: vec![],
                checks: BTreeMap::from([("baseline".into(), "passed".into())]),
                diagnostic: None,
            })
            .await
            .unwrap();
        assert_eq!(building.state, BuildState::Building);
        fs::write(
            directory.path().join("schematics/main.cmmn"),
            "<definitions id=\"changed\"/>",
        )
        .unwrap();
        let stale = runtime.build_request().await.unwrap().unwrap();
        assert_eq!(stale.state, BuildState::Stale);
        assert!(
            runtime
                .update_build(BuildUpdate {
                    request_id: stale.request_id,
                    expected_request_revision: stale.request_revision,
                    state: BuildState::Complete,
                    changed_paths: vec!["src/lib.rs".into()],
                    checks: BTreeMap::from([("baseline".into(), "passed".into())]),
                    diagnostic: None
                })
                .await
                .is_err()
        );
        drop(runtime);
        assert_eq!(
            WorkflowStore::open(directory.path())
                .unwrap()
                .build()
                .unwrap()
                .state,
            BuildState::Stale
        );
    }
    fn command(
        store: &mut WorkflowStore,
        record: &BuildPlanRecord,
        action: crate::delivery_protocol::BuildControlAction,
    ) -> Result<BuildPlanRecord> {
        store.control_plan(crate::delivery_protocol::BuildControlRequest {
            plan_id: record.manifest.plan_id.clone(),
            expected_progress_revision: record.progress.progress_revision,
            claim_token: record
                .progress
                .active_claim
                .as_ref()
                .map(|c| c.claim_token.clone()),
            action,
        })
    }

    #[test]
    fn design_edits_upcoming_graph_steps_without_a_claim() {
        use crate::delivery_protocol::{BuildControlAction as A, BuildStep};
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let plan = store
            .save_plan(build_plan(
                "planned",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        let step = |id: &str| BuildStep {
            id: id.into(),
            work_item_id: Some("work-one".into()),
            label: format!("Verify {id} behavior"),
            outcome: "A bounded outcome".into(),
            checks: vec!["verified".into()],
            ..Default::default()
        };
        let edit = |upsert, remove| A::EditPlannedSteps { upsert, remove };
        let mut needed = step("needed");
        needed.depends_on = vec!["first".into()];
        let queued = command(
            &mut store,
            &plan,
            edit(
                vec![step("first"), needed.clone(), step("obsolete")],
                vec![],
            ),
        )
        .unwrap();
        assert!(command(&mut store, &plan, edit(vec![step("stale")], vec![])).is_err());
        assert!(command(&mut store, &queued, edit(vec![], vec!["first".into()])).is_err());
        needed.label = "Verify updated behavior".into();
        let updated = command(
            &mut store,
            &queued,
            edit(vec![needed.clone()], vec!["obsolete".into()]),
        )
        .unwrap();
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let saved = store.plan("planned").unwrap();
        assert_eq!(
            saved.progress.progress_revision,
            updated.progress.progress_revision
        );
        assert_eq!(
            saved.progress.execution.tracking.steps,
            vec![step("first"), needed.clone()]
        );
        let running = store
            .claim_next("planned", saved.progress.progress_revision)
            .unwrap();
        assert!(command(&mut store, &running, edit(vec![needed], vec![])).is_err());
        command(
            &mut store,
            &running,
            A::StartStep {
                step_id: "first".into(),
            },
        )
        .unwrap();
    }

    #[test]
    fn readable_steps_report_incremental_progress_and_finalization_after_restart() {
        use crate::delivery_protocol::{
            BuildControlAction as A, BuildPlanCompletion, BuildStep, BuildWorkItemEvidence,
        };
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut r = build_plan(
            "readable",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        r.progress.execution.tracking.required = true;
        r = store.save_plan(r).unwrap();
        let legacy = serde_json::to_value(&r).unwrap();
        let mut legacy_no_tracking = legacy.clone();
        legacy_no_tracking["progress"]["execution"]
            .as_object_mut()
            .unwrap()
            .remove("tracking");
        let decoded: BuildPlanRecord = serde_json::from_value(legacy_no_tracking).unwrap();
        assert!(!decoded.progress.execution.tracking.required);
        r = store
            .claim_next("readable", r.progress.progress_revision)
            .unwrap();
        let step = |id: &str, parent: Option<&str>, depends: Vec<String>| BuildStep {
            id: id.into(),
            work_item_id: parent.map(str::to_owned),
            label: format!("Verify {id} behavior"),
            outcome: "A bounded in-scope outcome".into(),
            checks: vec!["verified".into()],
            depends_on: depends,
            ..Default::default()
        };
        let mut cyclic = step("cycle", Some("work-one"), vec!["cycle".into()]);
        assert!(
            command(
                &mut store,
                &r,
                A::PublishSteps {
                    steps: vec![cyclic.clone()]
                }
            )
            .is_err()
        );
        cyclic.depends_on.clear();
        cyclic.work_item_id = Some("outside".into());
        assert!(
            command(
                &mut store,
                &r,
                A::PublishSteps {
                    steps: vec![cyclic]
                }
            )
            .is_err()
        );
        r = command(
            &mut store,
            &r,
            A::PublishSteps {
                steps: vec![
                    step("implementation", Some("work-one"), vec![]),
                    step(
                        "verification",
                        Some("work-one"),
                        vec!["implementation".into()],
                    ),
                ],
            },
        )
        .unwrap();
        assert!(
            command(
                &mut store,
                &r,
                A::StartStep {
                    step_id: "verification".into()
                }
            )
            .is_err()
        );
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "implementation".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::Activity {
                step_id: None,
                phase: Some(crate::delivery_protocol::BuildActivityPhase::Clarifying),
                text: "Running validation tests".into(),
            },
        )
        .unwrap();
        r = command(&mut store, &r, A::Heartbeat).unwrap();
        assert_eq!(
            r.progress.execution.tracking.results["implementation"].state,
            "active"
        );
        r = command(
            &mut store,
            &r,
            A::ReportStep {
                step_id: "implementation".into(),
                checks: BTreeMap::from([("verified".into(), "passed".into())]),
                diagnostic: None,
            },
        )
        .unwrap();
        assert_eq!(
            r.progress.work_item_states["work-one"],
            BuildWorkItemState::Active
        );
        let result = |r: &BuildPlanRecord| BuildPlanCompletion {
            plan_id: "readable".into(),
            expected_progress_revision: r.progress.progress_revision,
            claim_token: r
                .progress
                .active_claim
                .as_ref()
                .unwrap()
                .claim_token
                .clone(),
            evidence: BuildWorkItemEvidence {
                work_item_id: "work-one".into(),
                checks: BTreeMap::from([("baseline".into(), "passed".into())]),
                changed_paths: vec![],
                physical_effects: vec![],
                diagnostic: None,
            },
        };
        assert!(store.record_result(result(&r), true).is_err());
        let before = r.clone();
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        r = store.plan("readable").unwrap();
        assert_eq!(
            r.progress.execution.tracking,
            before.progress.execution.tracking
        );
        assert_eq!(r.evidence, before.evidence);
        r = store
            .claim_next("readable", r.progress.progress_revision)
            .unwrap();
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "verification".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::ReportStep {
                step_id: "verification".into(),
                checks: BTreeMap::from([("verified".into(), "failed".into())]),
                diagnostic: Some("Regression needs correction".into()),
            },
        )
        .unwrap();
        assert!(store.record_result(result(&r), true).is_err());
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "verification".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::ReportStep {
                step_id: "verification".into(),
                checks: BTreeMap::from([("verified".into(), "passed".into())]),
                diagnostic: None,
            },
        )
        .unwrap();
        r = store.record_result(result(&r), true).unwrap();
        assert!(
            store
                .complete_plan(
                    "readable",
                    r.progress.progress_revision,
                    "sha256:done".into(),
                    BTreeMap::from([("integration".into(), "passed".into())])
                )
                .is_err()
        );
        r = command(&mut store, &r, A::BeginFinalization).unwrap();
        let final_token = r
            .progress
            .execution
            .tracking
            .finalization_token
            .clone()
            .unwrap();
        let final_command = |store: &mut WorkflowStore, r: &BuildPlanRecord, action| {
            store.control_plan(crate::delivery_protocol::BuildControlRequest {
                plan_id: "readable".into(),
                expected_progress_revision: r.progress.progress_revision,
                claim_token: Some(final_token.clone()),
                action,
            })
        };
        r = final_command(
            &mut store,
            &r,
            A::PublishSteps {
                steps: vec![step("integration", None, vec!["verification".into()])],
            },
        )
        .unwrap();
        r = final_command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "integration".into(),
            },
        )
        .unwrap();
        r = command(&mut store, &r, A::Pause).unwrap();
        assert!(!r.progress.execution.paused);
        assert!(
            final_command(
                &mut store,
                &r,
                A::ReportStep {
                    step_id: "integration".into(),
                    checks: BTreeMap::new(),
                    diagnostic: None
                }
            )
            .is_err()
        );
        r = final_command(&mut store, &r, A::Checkpoint).unwrap();
        assert!(r.progress.execution.paused);
        assert!(r.progress.execution.tracking.active_step.is_none());
        r = command(&mut store, &r, A::Resume).unwrap();
        r = command(&mut store, &r, A::BeginFinalization).unwrap();
        let new_token = r
            .progress
            .execution
            .tracking
            .finalization_token
            .clone()
            .unwrap();
        assert_ne!(new_token, final_token);
        assert!(final_command(&mut store, &r, A::Heartbeat).is_err());
        let finish = |store: &mut WorkflowStore, r: &BuildPlanRecord, action| {
            store.control_plan(crate::delivery_protocol::BuildControlRequest {
                plan_id: "readable".into(),
                expected_progress_revision: r.progress.progress_revision,
                claim_token: Some(new_token.clone()),
                action,
            })
        };
        r = finish(
            &mut store,
            &r,
            A::StartStep {
                step_id: "integration".into(),
            },
        )
        .unwrap();
        r = finish(
            &mut store,
            &r,
            A::ReportStep {
                step_id: "integration".into(),
                checks: BTreeMap::from([("verified".into(), "passed".into())]),
                diagnostic: None,
            },
        )
        .unwrap();
        assert!(
            store
                .complete_plan(
                    "readable",
                    r.progress.progress_revision,
                    "sha256:done".into(),
                    BTreeMap::from([("integration".into(), "failed".into())])
                )
                .is_err()
        );
        r = store
            .complete_plan(
                "readable",
                r.progress.progress_revision,
                "sha256:done".into(),
                BTreeMap::from([("integration".into(), "passed".into())]),
            )
            .unwrap();
        assert_eq!(r.progress.state, BuildPlanState::Complete);
    }

    #[test]
    fn readable_skip_preserves_independent_sibling_execution() {
        use crate::delivery_protocol::{BuildControlAction as A, BuildStep};
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut r = store
            .save_plan(build_plan(
                "sibling",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        r = store
            .claim_next("sibling", r.progress.progress_revision)
            .unwrap();
        let step = |id: &str, dependencies| BuildStep {
            id: id.into(),
            work_item_id: Some("work-one".into()),
            label: format!("Verify {id}"),
            outcome: "A bounded outcome".into(),
            checks: vec!["verified".into()],
            depends_on: dependencies,
            ..Default::default()
        };
        r = command(
            &mut store,
            &r,
            A::PublishSteps {
                steps: vec![
                    step("skip", vec![]),
                    step("independent", vec![]),
                    step("dependent", vec!["skip".into()]),
                ],
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "skip".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::SkipStep {
                step_id: "skip".into(),
                skipped: true,
            },
        )
        .unwrap();
        r = command(&mut store, &r, A::Checkpoint).unwrap();
        assert!(r.progress.active_claim.is_none());
        r = store
            .claim_next("sibling", r.progress.progress_revision)
            .unwrap();
        assert!(
            command(
                &mut store,
                &r,
                A::StartStep {
                    step_id: "dependent".into()
                }
            )
            .is_err()
        );
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "independent".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::ReportStep {
                step_id: "independent".into(),
                checks: BTreeMap::from([("verified".into(), "passed".into())]),
                diagnostic: None,
            },
        )
        .unwrap();
        r = command(&mut store, &r, A::Checkpoint).unwrap();
        assert!(r.progress.active_claim.is_none());
        assert!(
            store
                .claim_next("sibling", r.progress.progress_revision)
                .is_err()
        );
        assert_ne!(
            r.progress.work_item_states["work-one"],
            BuildWorkItemState::Complete
        );
    }

    #[test]
    fn readable_finalization_restarts_with_new_authority_and_retains_step_evidence() {
        use crate::delivery_protocol::{BuildControlAction as A, BuildStep};
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut r = build_plan(
            "final-restart",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Complete,
        );
        r.progress.state = BuildPlanState::Ready;
        r.progress.execution.tracking.required = true;
        r = store.save_plan(r).unwrap();
        r = command(&mut store, &r, A::BeginFinalization).unwrap();
        let old_token = r
            .progress
            .execution
            .tracking
            .finalization_token
            .clone()
            .unwrap();
        let submit = |store: &mut WorkflowStore, r: &BuildPlanRecord, action| {
            store.control_plan(crate::delivery_protocol::BuildControlRequest {
                plan_id: "final-restart".into(),
                expected_progress_revision: r.progress.progress_revision,
                claim_token: Some(old_token.clone()),
                action,
            })
        };
        r = submit(
            &mut store,
            &r,
            A::PublishSteps {
                steps: vec![BuildStep {
                    id: "final-check".into(),
                    work_item_id: None,
                    label: "Verify integration and publications".into(),
                    outcome: "The scoped build is usable".into(),
                    checks: vec!["integration".into()],
                    depends_on: vec![],
                    ..Default::default()
                }],
            },
        )
        .unwrap();
        r = submit(
            &mut store,
            &r,
            A::StartStep {
                step_id: "final-check".into(),
            },
        )
        .unwrap();
        assert!(
            submit(
                &mut store,
                &r,
                A::Activity {
                    step_id: None,
                    phase: Some(crate::delivery_protocol::BuildActivityPhase::Clarifying),
                    text: "http://localhost/?daemonToken=secret".into()
                }
            )
            .is_err()
        );
        let snapshot = crate::workflow_graph::load(&store.root.join("builds.grafeo"))
            .unwrap()
            .unwrap();
        assert_eq!(snapshot["final-restart"], r);
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        r = store.plan("final-restart").unwrap();
        assert!(r.progress.execution.tracking.finalization_token.is_none());
        assert!(r.progress.execution.tracking.active_step.is_none());
        assert_eq!(
            r.progress.execution.tracking.results["final-check"].state,
            "pending"
        );
        assert!(submit(&mut store, &r, A::Heartbeat).is_err());
        r = command(&mut store, &r, A::BeginFinalization).unwrap();
        assert_ne!(
            r.progress.execution.tracking.finalization_token.as_ref(),
            Some(&old_token)
        );
        let mut corrupt = r.clone();
        corrupt
            .progress
            .execution
            .tracking
            .results
            .get_mut("final-check")
            .unwrap()
            .state = "complete".into();
        assert!(validate_build_plan(&corrupt, "runtime-project").is_err());
    }

    #[test]
    fn readable_guidance_and_skip_are_durable_revision_checked_and_cooperative() {
        use crate::delivery_protocol::{BuildControlAction as A, BuildStep};
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut r = store
            .save_plan(build_plan(
                "guidance",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        r = store
            .claim_next("guidance", r.progress.progress_revision)
            .unwrap();
        r = command(
            &mut store,
            &r,
            A::PublishSteps {
                steps: vec![BuildStep {
                    id: "edit".into(),
                    work_item_id: Some("work-one".into()),
                    label: "Add bounded validation".into(),
                    outcome: "Validation rejects invalid input".into(),
                    checks: vec!["verified".into()],
                    depends_on: vec![],
                    ..Default::default()
                }],
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "edit".into(),
            },
        )
        .unwrap();
        let old = r.clone();
        r = command(
            &mut store,
            &r,
            A::Guide {
                work_item_id: Some("work-one".into()),
                step_id: Some("edit".into()),
                text: "Use the existing validator".into(),
            },
        )
        .unwrap();
        assert!(
            command(
                &mut store,
                &old,
                A::Activity {
                    step_id: None,
                    phase: Some(crate::delivery_protocol::BuildActivityPhase::Clarifying),
                    text: "stale update".into()
                }
            )
            .is_err()
        );
        let guidance_id = r.progress.execution.tracking.guidance[0].id.clone();
        r = command(&mut store, &r, A::Checkpoint).unwrap();
        assert!(
            command(
                &mut store,
                &r,
                A::ReportStep {
                    step_id: "edit".into(),
                    checks: BTreeMap::from([("verified".into(), "passed".into())]),
                    diagnostic: None
                }
            )
            .is_err()
        );
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        r = store.plan("guidance").unwrap();
        assert_eq!(
            r.progress.execution.tracking.guidance[0].text,
            "Use the existing validator"
        );
        r = store
            .claim_next("guidance", r.progress.progress_revision)
            .unwrap();
        r = command(
            &mut store,
            &r,
            A::AcknowledgeGuidance {
                guidance_id,
                status: "replanningRequired".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::Guide {
                work_item_id: Some("work-one".into()),
                step_id: Some("edit".into()),
                text: "Keep existing scope".into(),
            },
        )
        .unwrap();
        let latest = r
            .progress
            .execution
            .tracking
            .guidance
            .last()
            .unwrap()
            .id
            .clone();
        r = command(&mut store, &r, A::Checkpoint).unwrap();
        r = command(
            &mut store,
            &r,
            A::AcknowledgeGuidance {
                guidance_id: latest,
                status: "acknowledged".into(),
            },
        )
        .unwrap();
        r = command(
            &mut store,
            &r,
            A::StartStep {
                step_id: "edit".into(),
            },
        )
        .unwrap();
        let old_token = r
            .progress
            .active_claim
            .as_ref()
            .unwrap()
            .claim_token
            .clone();
        r = command(
            &mut store,
            &r,
            A::SkipStep {
                step_id: "edit".into(),
                skipped: true,
            },
        )
        .unwrap();
        assert_eq!(
            r.progress.execution.tracking.results["edit"].state,
            "active"
        );
        r = command(&mut store, &r, A::Checkpoint).unwrap();
        assert!(r.progress.active_claim.is_none());
        assert_eq!(
            r.progress.execution.tracking.results["edit"].state,
            "skipped"
        );
        assert!(
            store
                .claim_next("guidance", r.progress.progress_revision)
                .is_err()
        );
        assert!(
            store
                .control_plan(crate::delivery_protocol::BuildControlRequest {
                    plan_id: "guidance".into(),
                    expected_progress_revision: r.progress.progress_revision,
                    claim_token: Some(old_token),
                    action: A::Activity {
                        step_id: None,
                        phase: Some(crate::delivery_protocol::BuildActivityPhase::Clarifying),
                        text: "released worker".into()
                    }
                })
                .is_err()
        );
        r = command(
            &mut store,
            &r,
            A::SkipStep {
                step_id: "edit".into(),
                skipped: false,
            },
        )
        .unwrap();
        r = store
            .claim_next("guidance", r.progress.progress_revision)
            .unwrap();
        assert_eq!(
            r.progress.execution.tracking.results["edit"].state,
            "pending"
        );
        assert_eq!(
            r.progress.execution.tracking.guidance[0].status,
            "superseded"
        );
        assert!(
            command(
                &mut store,
                &r,
                A::PublishSteps {
                    steps: vec![r.progress.execution.tracking.steps[0].clone()]
                }
            )
            .is_err()
        );
    }
    #[test]
    fn cooperative_controls_survive_restart_and_refuse_stale_workers() {
        use crate::delivery_protocol::BuildControlAction as Action;
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut record = store
            .save_plan(build_plan(
                "controlled",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        record = store
            .claim_next("controlled", record.progress.progress_revision)
            .unwrap();
        let old = record.clone();
        record = command(&mut store, &record, Action::Pause).unwrap();
        assert!(record.progress.execution.pause_requested && !record.progress.execution.paused);
        assert!(record.execution_allowed().is_err());
        assert!(command(&mut store, &old, Action::Heartbeat).is_err());
        assert!(command(&mut store, &record, Action::Resume).is_err());
        record = command(&mut store, &record, Action::Checkpoint).unwrap();
        assert!(record.progress.execution.paused && record.progress.active_claim.is_none());
        assert!(
            store
                .claim_next("controlled", record.progress.progress_revision)
                .is_err()
        );
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        record = store.plan("controlled").unwrap();
        assert!(record.progress.execution.paused);
        record = command(&mut store, &record, Action::Resume).unwrap();
        record = store
            .claim_next("controlled", record.progress.progress_revision)
            .unwrap();
        assert_ne!(
            record.progress.active_claim.as_ref().unwrap().claim_token,
            old.progress.active_claim.unwrap().claim_token
        );
        assert!(record.execution_allowed().is_ok());
    }

    #[test]
    fn disabled_prerequisites_block_dependents_and_never_count_as_complete() {
        use crate::delivery_protocol::BuildControlAction as Action;
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut record = build_plan(
            "toggle",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        let mut second = record.manifest.work_items[0].clone();
        second.work_item_id = "second".into();
        second.depends_on = vec!["work-one".into()];
        record.manifest.work_items.push(second);
        record
            .progress
            .work_item_states
            .insert("second".into(), BuildWorkItemState::Pending);
        record = store.save_plan(record).unwrap();
        record = command(
            &mut store,
            &record,
            Action::SetEnabled {
                work_item_id: "work-one".into(),
                enabled: false,
            },
        )
        .unwrap();
        assert!(
            store
                .claim_next("toggle", record.progress.progress_revision)
                .is_err()
        );
        assert!(
            store
                .complete_plan(
                    "toggle",
                    record.progress.progress_revision,
                    "g".into(),
                    BTreeMap::new()
                )
                .is_err()
        );
        record = command(
            &mut store,
            &record,
            Action::SetEnabled {
                work_item_id: "work-one".into(),
                enabled: true,
            },
        )
        .unwrap();
        record = store
            .claim_next("toggle", record.progress.progress_revision)
            .unwrap();
        record = command(
            &mut store,
            &record,
            Action::SetEnabled {
                work_item_id: "work-one".into(),
                enabled: false,
            },
        )
        .unwrap();
        assert!(record.execution_allowed().is_err());
        record = command(&mut store, &record, Action::Checkpoint).unwrap();
        assert!(record.progress.active_claim.is_none());
        assert_eq!(
            record.progress.work_item_states["work-one"],
            BuildWorkItemState::Pending
        );
    }

    #[test]
    fn mvp_handoff_requires_actual_baseline_and_answer_acknowledgment() {
        use crate::delivery_protocol::{
            BuildControlAction as Action, BuildPlanCompletion, BuildWorkItemEvidence,
        };
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut record = store
            .save_plan(build_plan(
                "mvp",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        record = store
            .claim_next("mvp", record.progress.progress_revision)
            .unwrap();
        record = command(
            &mut store,
            &record,
            Action::FinishMvp {
                work_item_id: "work-one".into(),
            },
        )
        .unwrap();
        assert!(record.execution_allowed().is_err());
        record = command(&mut store, &record, Action::Checkpoint).unwrap();
        assert!(record.execution_allowed().is_ok());
        record = command(
            &mut store,
            &record,
            Action::Ask {
                work_item_id: "work-one".into(),
                entity_refs: vec!["urn:ssw:p:o#one".into()],
                text: "Which base response is required?".into(),
                blocking: true,
            },
        )
        .unwrap();
        assert!(record.progress.active_claim.is_none());
        assert!(
            store
                .claim_next("mvp", record.progress.progress_revision)
                .is_err()
        );
        let question_id = record.progress.execution.questions[0].id.clone();
        record = command(
            &mut store,
            &record,
            Action::Answer {
                question_id: question_id.clone(),
                answer: "Use the modeled response; defer replay".into(),
            },
        )
        .unwrap();
        record = store
            .claim_next("mvp", record.progress.progress_revision)
            .unwrap();
        let completion = |r: &BuildPlanRecord, passed: bool| BuildPlanCompletion {
            plan_id: "mvp".into(),
            expected_progress_revision: r.progress.progress_revision,
            claim_token: r
                .progress
                .active_claim
                .as_ref()
                .unwrap()
                .claim_token
                .clone(),
            evidence: BuildWorkItemEvidence {
                work_item_id: "work-one".into(),
                changed_paths: vec!["src/base.rs".into()],
                physical_effects: vec!["Implement modeled response".into()],
                checks: BTreeMap::from([(
                    "baseline".into(),
                    if passed { "passed" } else { "failed" }.into(),
                )]),
                diagnostic: Some(
                    "Follow-up only: consider replay through explicit replanning".into(),
                ),
            },
        };
        assert!(
            store
                .record_result(completion(&record, true), true)
                .is_err()
        );
        record = command(
            &mut store,
            &record,
            Action::AcknowledgeAnswer { question_id },
        )
        .unwrap();
        assert!(
            store
                .record_result(completion(&record, false), true)
                .is_err()
        );
        record = store
            .record_result(completion(&record, false), false)
            .unwrap();
        assert_eq!(
            record.progress.work_item_states["work-one"],
            BuildWorkItemState::Failed
        );
        record = store
            .claim_next("mvp", record.progress.progress_revision)
            .unwrap();
        record = store
            .record_result(completion(&record, true), true)
            .unwrap();
        assert_eq!(
            record.progress.work_item_states["work-one"],
            BuildWorkItemState::Complete
        );
        assert_eq!(record.manifest.work_items.len(), 1);
        assert!(
            command(
                &mut store,
                &record,
                Action::SetEnabled {
                    work_item_id: "work-one".into(),
                    enabled: false
                }
            )
            .is_err()
        );
    }

    #[test]
    fn graph_migration_is_idempotent_and_legacy_files_are_read_only_backups() {
        let directory = fixture();
        let root = directory.path().join(".ss/workflows/builds/migrated");
        fs::create_dir_all(&root).unwrap();
        let mut original = build_plan(
            "migrated",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        original.manifest.work_items[0].baseline = Default::default();
        atomic_json(&root.join("manifest.json"), &original.manifest).unwrap();
        atomic_json(&root.join("progress.json"), &original.progress).unwrap();
        atomic_json(&root.join("evidence.json"), &original.evidence).unwrap();
        let backup = fs::read(root.join("progress.json")).unwrap();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        assert_eq!(store.plan("migrated").unwrap(), original);
        let record = command(
            &mut store,
            &original,
            crate::delivery_protocol::BuildControlAction::Pause,
        )
        .unwrap();
        assert_eq!(fs::read(root.join("progress.json")).unwrap(), backup);
        drop(store);
        let store = WorkflowStore::open(directory.path()).unwrap();
        assert_eq!(store.plan("migrated").unwrap(), record);
        assert_eq!(store.plans().len(), 1);
        assert_eq!(store.plan("migrated").unwrap().manifest, original.manifest);
    }

    #[test]
    fn graph_failure_does_not_acknowledge_or_publish_partial_control() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let record = store
            .save_plan(build_plan(
                "atomic",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        let path = store.root.join("builds.grafeo");
        let before = fs::read(&path).unwrap();
        fs::create_dir(store.root.join("builds.pending")).unwrap();
        assert!(
            command(
                &mut store,
                &record,
                crate::delivery_protocol::BuildControlAction::Pause
            )
            .is_err()
        );
        assert_eq!(store.plan("atomic").unwrap(), record);
        assert_eq!(fs::read(path).unwrap(), before);
    }

    #[test]
    fn questions_are_bounded_and_disabled_work_keeps_permission_policy() {
        use crate::delivery_protocol::BuildControlAction as Action;
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut record = build_plan(
            "questions",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        record.manifest.work_items[0].modification_policy =
            crate::delivery_protocol::ModificationPolicy::Ask;
        record = store.save_plan(record).unwrap();
        record = command(
            &mut store,
            &record,
            Action::SetEnabled {
                work_item_id: "work-one".into(),
                enabled: true,
            },
        )
        .unwrap();
        assert!(!record.modification_authorized(&record.manifest.work_items[0]));
        record = store
            .claim_next("questions", record.progress.progress_revision)
            .unwrap();
        assert!(
            command(
                &mut store,
                &record,
                Action::Ask {
                    work_item_id: "work-one".into(),
                    entity_refs: vec!["urn:ssw:p:other#sibling".into()],
                    text: "Invent scope".into(),
                    blocking: false
                }
            )
            .is_err()
        );
        assert!(
            command(
                &mut store,
                &record,
                Action::Ask {
                    work_item_id: "work-one".into(),
                    entity_refs: vec![record.manifest.scope_ref.clone()],
                    text: "x".repeat(4097),
                    blocking: false
                }
            )
            .is_err()
        );
    }
    #[tokio::test]
    async fn live_http_and_mcp_share_one_queue_and_legacy_writes_are_gone() {
        use axum::{
            Extension,
            body::{Body, to_bytes},
            http::{Request, StatusCode},
        };
        use tower::ServiceExt;
        let directory = planning_fixture();
        let runtime =
            ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
        runtime
            .graph
            .attach_workflow(Arc::new(runtime.clone()))
            .await;
        let router = crate::app(runtime.app.clone())
            .merge(crate::runtime_routes())
            .layer(Extension(runtime.clone()));
        // Bare local URLs work without any credential or launch query string.
        for path in ["/api/runtime/health", "/api/runtime/live-sessions"] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
        }
        let auth = format!(
            "projectId={}&generation={}",
            runtime.project_id, runtime.generation
        );
        let state = runtime.live_state().await.unwrap();
        let target = state
            .nodes
            .values()
            .find(|n| n.input.source_id == "Checkout")
            .unwrap();
        let response=router.clone().oneshot(Request::builder().method("POST").uri(format!("/api/runtime/live-sessions?{auth}")).header("content-type","application/json").body(Body::from(serde_json::json!({"action":"start","chatId":"chat","name":"Checkout","scopeRef":target.input.id}).to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let response: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        let id = response["sessionId"].as_str().unwrap();
        let state = crate::schematic_mcp::WorkflowBackend::live_state(&runtime)
            .await
            .unwrap();
        assert!(state.sessions.contains_key(id));
        assert!(!state.sessions[id].tasks.is_empty());
        crate::schematic_mcp::WorkflowBackend::live_command(
            &runtime,
            crate::live_sessions::Command::Execute {
                session_id: id.into(),
                running: true,
                task_id: None,
                scope_ref: None,
            },
        )
        .await
        .unwrap();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/runtime/build-plans?{auth}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::GONE);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/runtime/live-sessions?token=bad&projectId=bad&generation=bad")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(!response.status().is_success());
    }
    #[tokio::test]
    async fn completed_node_statuses_advance_once_survive_restart_and_preserve_scope() {
        use crate::delivery_protocol::{BuildPlanCompletion, BuildWorkItemEvidence};
        for (from, to) in [("new", "modify"), ("modify", "locked")] {
            let directory = planning_fixture();
            let path = directory.path().join("schematics/main.cmmn");
            let original = fs::read_to_string(&path).unwrap().replace(
                "implementationStatus=\"modify\"",
                &format!("implementationStatus=\"{from}\""),
            );
            fs::write(&path, &original).unwrap();
            let mut runtime =
                ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
            let summary = runtime.graph.summary().await;
            let mut record = runtime
                .create_build_plan(CreateBuildPlanRequest {
                    chat: Default::default(),
                    protocol_version: BUILD_PLAN_PROTOCOL_VERSION.into(),
                    project_id: "runtime-project".into(),
                    diagram_path: "main.cmmn".into(),
                    selected_entity_ref: Some("Checkout".into()),
                    expected_source_manifest_revision: summary.source_manifest_revision,
                    expected_graph_revision: summary.revision,
                    semantic_bump: None,
                    expected_prior_version: None,
                })
                .await
                .unwrap();
            record = activate_test_plan(&runtime, record).await;
            record = runtime
                .claim_next_build_item(&record.manifest.plan_id, record.progress.progress_revision)
                .await
                .unwrap();
            let evidence = |record: &BuildPlanRecord| BuildPlanCompletion {
                plan_id: record.manifest.plan_id.clone(),
                expected_progress_revision: record.progress.progress_revision,
                claim_token: record
                    .progress
                    .active_claim
                    .as_ref()
                    .unwrap()
                    .claim_token
                    .clone(),
                evidence: BuildWorkItemEvidence {
                    work_item_id: record
                        .progress
                        .active_claim
                        .as_ref()
                        .unwrap()
                        .work_item_id
                        .clone(),
                    changed_paths: vec!["src/checkout.rs".into()],
                    physical_effects: vec!["implementation: checkout".into()],
                    checks: BTreeMap::from([
                        ("baseline".into(), "passed".into()),
                        ("test".into(), "passed".into()),
                    ]),
                    diagnostic: None,
                },
            };
            record = runtime
                .record_build_item(evidence(&record), false)
                .await
                .unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
            assert!(record.evidence.node_status_transitions.is_empty());
            record = runtime
                .claim_next_build_item(&record.manifest.plan_id, record.progress.progress_revision)
                .await
                .unwrap();
            if from == "new" {
                let mut browser = session(&runtime, "editing-browser");
                browser.dirty_documents = vec!["main.cmmn".into()];
                runtime.register_session(browser).await.unwrap();
            }
            let stale = evidence(&record);
            record = runtime
                .record_build_item(stale.clone(), true)
                .await
                .unwrap();
            if from == "new" {
                assert_eq!(fs::read_to_string(&path).unwrap(), original);
                assert!(
                    record
                        .evidence
                        .node_status_transitions
                        .values()
                        .all(|t| !t.applied)
                );
                // Simulate interruption after atomic source publication but before receipt acknowledgment.
                fs::write(
                    &path,
                    original.replace(
                        "implementationStatus=\"new\"",
                        "implementationStatus=\"modify\"",
                    ),
                )
                .unwrap();
                drop(runtime);
                runtime = ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test())
                    .unwrap();
                assert_eq!(runtime.build_plans().await.len(), 1);
                record = runtime.build_plan(&record.manifest.plan_id).await.unwrap();
            }
            let transitioned = fs::read_to_string(&path).unwrap();
            assert_eq!(
                transitioned,
                original.replace(
                    &format!("implementationStatus=\"{from}\""),
                    &format!("implementationStatus=\"{to}\"")
                )
            );
            assert_eq!(record.evidence.node_status_transitions.len(), 1);
            assert!(
                record
                    .evidence
                    .node_status_transitions
                    .values()
                    .all(|t| t.applied)
            );
            assert!(runtime.record_build_item(stale, true).await.is_err());
            wait_for_graph_refresh(&runtime).await;
            assert_eq!(runtime.build_plans().await.len(), 1);
            assert_eq!(fs::read_to_string(&path).unwrap(), transitioned);
            drop(runtime);
            let runtime =
                ProjectRuntime::load(directory.path(), LoadOptions::deterministic_test()).unwrap();
            let record = runtime.build_plan(&record.manifest.plan_id).await.unwrap();
            let record = runtime
                .claim_next_build_item(&record.manifest.plan_id, record.progress.progress_revision)
                .await
                .unwrap();
            let context = runtime
                .build_item_context(&record.manifest.plan_id)
                .await
                .unwrap();
            assert_eq!(
                context.focused_item.element_type,
                "integration-verification"
            );
            let record = runtime
                .record_build_item(evidence(&record), true)
                .await
                .unwrap();
            assert_eq!(record.evidence.node_status_transitions.len(), 1);
            assert_eq!(fs::read_to_string(&path).unwrap(), transitioned);
            // Real behavior/name edits still invalidate the captured scope.
            fs::write(
                &path,
                transitioned.replace("name=\"Checkout\"", "name=\"Changed behavior\""),
            )
            .unwrap();
            runtime
                .graph
                .notify_document_changed(
                    "main.cmmn",
                    crate::schematic_mcp::DocumentChangeKind::Replaced,
                )
                .await;
            wait_for_graph_refresh(&runtime).await;
            assert!(runtime.build_plans().await.iter().all(|p| !p.is_current));
        }
    }
    #[test]
    fn chat_plan_resume_preserves_exact_revision_evidence_and_revalidates_source() {
        use crate::delivery_protocol::BuildControlAction as A;
        let directory = fixture();
        fs::write(directory.path().join("service.rs"), "original").unwrap();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut original = build_plan(
            "sdk",
            "urn:ssw:p:o#sdk",
            "sha256:sdk",
            BuildPlanState::Ready,
        );
        original.progress.permissions.insert(
            "work-one".into(),
            crate::delivery_protocol::BuildPermission {
                request_id: "permission-one".into(),
                project_id: original.manifest.project_id.clone(),
                plan_id: original.manifest.plan_id.clone(),
                work_item_id: "work-one".into(),
                scope_contract_revision: original.manifest.scope_contract_revision.clone(),
                affected_entity_refs: vec![original.manifest.scope_ref.clone()],
                proposed_changes: "Implement authorized SDK behavior".into(),
                decision: crate::delivery_protocol::BuildPermissionDecision::Approved,
                user_response: Some("Approved SDK behavior".into()),
            },
        );
        let permissions = original.progress.permissions.clone();
        let first = store.save_plan(original).unwrap();
        let evidence = first.evidence.clone();
        store
            .save_plan(build_plan(
                "memory",
                "urn:ssw:p:o#memory",
                "sha256:memory",
                BuildPlanState::Ready,
            ))
            .unwrap();
        let first = store.plan("sdk").unwrap();
        assert!(first.suspended);
        let resumed = command(&mut store, &first, A::Resume).unwrap();
        assert!(!resumed.suspended);
        assert_eq!(resumed.evidence, evidence);
        assert_eq!(resumed.progress.permissions, permissions);
        assert!(store.plan("memory").unwrap().suspended);
        let memory = store.plan("memory").unwrap();
        let _ = command(&mut store, &memory, A::Resume).unwrap();
        fs::write(directory.path().join("service.rs"), "changed").unwrap();
        // Editing guidance on an already suspended plan cannot bless a changed source tree.
        let first = store.plan("sdk").unwrap();
        command(
            &mut store,
            &first,
            A::Guide {
                work_item_id: Some("work-one".into()),
                step_id: None,
                text: "Use existing API".into(),
            },
        )
        .unwrap();
        // The comparison must still work after reloading the durable snapshot.
        drop(store);
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let first = store.plan("sdk").unwrap();
        let error = command(&mut store, &first, A::Resume)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Saved root: "));
        assert!(error.contains("current root: "));
        assert!(error.contains(r#"modified "service.rs""#));
        let stale = store.plan("sdk").unwrap();
        assert_eq!(stale.progress.diagnostic.as_deref(), Some(error.as_str()));
        assert_eq!(stale.progress.state, BuildPlanState::Stale);
        assert_eq!(stale.evidence, evidence);
        assert_eq!(stale.progress.permissions, permissions);
        assert!(stale.progress.active_claim.is_none());
    }

    #[test]
    fn same_scope_in_two_chats_never_reuses_another_chats_plan() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let first = store
            .save_plan(build_plan(
                "first",
                "urn:ssw:p:o#one",
                "sha256:a",
                BuildPlanState::Ready,
            ))
            .unwrap();
        assert!(
            matches!(store.version_decision_for_chat("urn:ssw:p:o#one", "sha256:a", None, None, "another-chat").unwrap(), VersionDecision::Create(v) if v == SemanticVersion::new(1,0,1))
        );
        assert!(matches!(
            store
                .version_decision_for_chat(
                    "urn:ssw:p:o#one",
                    "sha256:a",
                    None,
                    None,
                    &first.chat.id
                )
                .unwrap(),
            VersionDecision::Resume(_)
        ));
        let mut second = build_plan(
            "second",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        second.manifest.version = SemanticVersion::new(1, 0, 1);
        second.chat = crate::delivery_protocol::BuildChat {
            id: "another-chat".into(),
            name: "Second chat".into(),
        };
        store.save_plan(second).unwrap();
        assert_eq!(store.plans().iter().filter(|p| p.is_current).count(), 2);
        assert!(
            matches!(store.version_decision_for_chat("urn:ssw:p:o#one", "sha256:a", None, None, &first.chat.id).unwrap(), VersionDecision::Resume(r) if r.manifest.plan_id == "first")
        );
    }
    #[test]
    fn legacy_suspended_revision_requires_fresh_verification_without_a_source_snapshot() {
        let directory = fixture();
        let mut store = WorkflowStore::open(directory.path()).unwrap();
        let mut legacy = build_plan(
            "legacy-suspended",
            "urn:ssw:p:o#one",
            "sha256:a",
            BuildPlanState::Ready,
        );
        legacy.suspended = true;
        let legacy = store.save_plan(legacy).unwrap();
        let error = command(
            &mut store,
            &legacy,
            crate::delivery_protocol::BuildControlAction::Resume,
        )
        .unwrap_err();
        assert!(error.to_string().contains("snapshot is unavailable"));
        assert_eq!(
            store.plan("legacy-suspended").unwrap().progress.state,
            BuildPlanState::Stale
        );
    }
}
