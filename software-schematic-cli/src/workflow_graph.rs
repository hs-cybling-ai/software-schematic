//! Durable workflow namespace. A candidate graph snapshot is fsynced and renamed
//! before the runtime publishes a mutation. Schematic refresh never owns this file.
use crate::{
    Error, Result,
    delivery_protocol::{BuildPlanRecord, SemanticVersion},
};
use grafeo::{GrafeoDB, Value};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

fn graph_error(error: impl std::fmt::Display) -> Error {
    Error::Message(format!("workflow graph: {error}"))
}

pub fn load(path: &Path) -> Result<Option<BTreeMap<String, BuildPlanRecord>>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let db = GrafeoDB::import_snapshot(&bytes).map_err(graph_error)?;
    let result = db
        .execute("MATCH (p:BuildPlan) RETURN p.record, p.suspensionSourceInventory")
        .map_err(graph_error)?;
    let mut records = BTreeMap::new();
    for row in result.rows() {
        let json = row
            .first()
            .and_then(Value::as_str)
            .ok_or_else(|| graph_error("invalid plan record"))?;
        let mut record: BuildPlanRecord = serde_json::from_str(json).map_err(graph_error)?;
        record.suspension_source_inventory = row
            .get(1)
            .and_then(Value::as_str)
            .map(serde_json::from_str)
            .transpose()
            .map_err(graph_error)?;
        if records
            .insert(record.manifest.plan_id.clone(), record)
            .is_some()
        {
            return Err(graph_error("duplicate plan identity"));
        }
    }
    Ok(Some(records))
}

pub fn load_focus(path: &Path) -> Result<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    let db = GrafeoDB::import_snapshot(&fs::read(path)?).map_err(graph_error)?;
    let result = db
        .execute("MATCH (s:BuildSelection) RETURN s.planId")
        .map_err(graph_error)?;
    Ok(result
        .rows()
        .first()
        .and_then(|r| r.first())
        .and_then(Value::as_str)
        .map(str::to_owned))
}

pub fn load_versions(path: &Path) -> Result<BTreeMap<String, SemanticVersion>> {
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let db = GrafeoDB::import_snapshot(&fs::read(path)?).map_err(graph_error)?;
    let rows = db
        .execute("MATCH (v:BuildScopeVersion) RETURN v.scope, v.version")
        .map_err(graph_error)?;
    let mut versions = BTreeMap::new();
    for row in rows.rows() {
        let scope = row
            .first()
            .and_then(Value::as_str)
            .ok_or_else(|| graph_error("invalid scope version identity"))?;
        let version = row
            .get(1)
            .and_then(Value::as_str)
            .ok_or_else(|| graph_error("invalid scope version"))?;
        let version: SemanticVersion = serde_json::from_str(version).map_err(graph_error)?;
        if version.components().is_none() {
            return Err(graph_error("invalid semantic scope version"));
        }
        versions.insert(scope.into(), version);
    }
    Ok(versions)
}

#[cfg(test)]
pub fn save(path: &Path, records: &BTreeMap<String, BuildPlanRecord>) -> Result<()> {
    save_with_versions(path, records, &BTreeMap::new(), None)
}

pub fn save_with_versions(
    path: &Path,
    records: &BTreeMap<String, BuildPlanRecord>,
    versions: &BTreeMap<String, SemanticVersion>,
    current_plan_id: Option<&str>,
) -> Result<()> {
    let db = GrafeoDB::new_in_memory();
    if let Some(id) = current_plan_id.filter(|id| records.contains_key(*id)) {
        db.create_node_with_props(&["BuildSelection"], [("planId", Value::from(id))]);
    }
    let mut versions = versions.clone();
    for r in records.values() {
        let head = versions
            .entry(r.manifest.scope_ref.clone())
            .or_insert_with(|| r.manifest.version.clone());
        if r.manifest.version.components() > head.components() {
            *head = r.manifest.version.clone();
        }
    }
    for (scope, version) in &versions {
        db.create_node_with_props(
            &["BuildScopeVersion"],
            [
                ("scope", Value::from(scope.as_str())),
                (
                    "version",
                    Value::from(serde_json::to_string(version).map_err(graph_error)?),
                ),
            ],
        );
    }
    for record in records.values() {
        let inventory = record
            .suspension_source_inventory
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(graph_error)?;
        let plan = db.create_node_with_props(
            &["BuildPlan"],
            [
                ("id", Value::from(record.manifest.plan_id.as_str())),
                ("project", Value::from(record.manifest.project_id.as_str())),
                (
                    "record",
                    Value::from(serde_json::to_string(record).map_err(graph_error)?),
                ),
                (
                    "suspensionSourceInventory",
                    inventory.map(Value::from).unwrap_or(Value::Null),
                ),
            ],
        );
        let mut tasks = BTreeMap::new();
        let mut targets = BTreeMap::new();
        for item in &record.manifest.work_items {
            let task = db.create_node_with_props(
                &["BuildTask"],
                [
                    ("id", Value::from(item.work_item_id.as_str())),
                    ("label", Value::from(item.label.as_str())),
                    ("planId", Value::from(record.manifest.plan_id.as_str())),
                    (
                        "modificationPolicy",
                        Value::from(
                            serde_json::to_value(item.modification_policy)
                                .map_err(graph_error)?
                                .as_str()
                                .unwrap()
                                .to_owned(),
                        ),
                    ),
                    (
                        "enabled",
                        Value::from(record.task_enabled(&item.work_item_id)),
                    ),
                    (
                        "state",
                        Value::from(
                            serde_json::to_value(
                                record.progress.work_item_states[&item.work_item_id],
                            )
                            .map_err(graph_error)?
                            .as_str()
                            .unwrap()
                            .to_owned(),
                        ),
                    ),
                    (
                        "baseline",
                        Value::from(
                            serde_json::to_string(
                                record
                                    .progress
                                    .execution
                                    .legacy_baselines
                                    .get(&item.work_item_id)
                                    .unwrap_or(&item.baseline),
                            )
                            .map_err(graph_error)?,
                        ),
                    ),
                ],
            );
            db.create_edge(plan, task, "HAS_TASK");
            for reference in std::iter::once(&item.entity_ref)
                .chain(item.context_refs.iter())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let target = *targets.entry(reference.clone()).or_insert_with(|| {
                    db.create_node_with_props(
                        &["SchematicTarget"],
                        [("entityRef", Value::from(reference.as_str()))],
                    )
                });
                db.create_edge(
                    task,
                    target,
                    if reference == &item.entity_ref {
                        "TARGETS"
                    } else {
                        "READS_CONTEXT"
                    },
                );
            }
            tasks.insert(item.work_item_id.clone(), task);
        }
        for group in &record.manifest.task_groups {
            let node = db.create_node_with_props(
                &["BuildTaskGroup"],
                [
                    ("anchorRef", Value::from(group.anchor_ref.as_str())),
                    ("label", Value::from(group.label.as_str())),
                    ("planId", Value::from(record.manifest.plan_id.as_str())),
                ],
            );
            db.create_edge(plan, node, "HAS_GROUP");
            let anchor = *targets.entry(group.anchor_ref.clone()).or_insert_with(|| {
                db.create_node_with_props(
                    &["SchematicTarget"],
                    [("entityRef", Value::from(group.anchor_ref.as_str()))],
                )
            });
            db.create_edge(node, anchor, "ANCHORED_TO");
            for id in &group.work_item_ids {
                if let Some(task) = tasks.get(id) {
                    db.create_edge(node, *task, "HAS_TASK");
                }
            }
        }
        for item in &record.manifest.work_items {
            for dependency in &item.depends_on {
                if let Some(target) = tasks.get(dependency) {
                    db.create_edge(tasks[&item.work_item_id], *target, "DEPENDS_ON");
                }
            }
        }
        let control = db.create_node_with_props(
            &["BuildControl"],
            [(
                "record",
                Value::from(
                    serde_json::to_string(&record.progress.execution).map_err(graph_error)?,
                ),
            )],
        );
        db.create_edge(plan, control, "CONTROLLED_BY");
        for question in &record.progress.execution.questions {
            let node = db.create_node_with_props(
                &["BuildQuestion"],
                [(
                    "record",
                    Value::from(serde_json::to_string(question).map_err(graph_error)?),
                )],
            );
            db.create_edge(tasks[&question.work_item_id], node, "HAS_QUESTION");
            for reference in &question.entity_refs {
                if let Some(target) = targets.get(reference) {
                    db.create_edge(node, *target, "TARGETS");
                }
            }
            if let Some(answer) = &question.answer {
                let answer = db.create_node_with_props(
                    &["BuildAnswer"],
                    [("text", Value::from(answer.as_str()))],
                );
                db.create_edge(answer, node, "ANSWERS");
            }
        }
        for event in &record.progress.execution.events {
            let node = db.create_node_with_props(
                &["BuildEvent"],
                [(
                    "record",
                    Value::from(serde_json::to_string(event).map_err(graph_error)?),
                )],
            );
            db.create_edge(plan, node, "HAS_EVENT");
            if let Some(task) = event.work_item_id.as_ref().and_then(|id| tasks.get(id)) {
                db.create_edge(node, *task, "FOR_TASK");
            }
        }
    }
    let bytes = db.export_snapshot().map_err(graph_error)?;
    let temporary = path.with_extension("pending");
    let result = (|| -> Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub fn load_live(path: &Path) -> Result<Option<crate::live_sessions::LiveState>> {
    if !path.exists() {
        return Ok(None);
    }
    let db = GrafeoDB::import_snapshot(&fs::read(path)?).map_err(graph_error)?;
    let rows = db
        .execute("MATCH (s:LiveState) RETURN s.record")
        .map_err(graph_error)?;
    let json = rows
        .rows()
        .first()
        .and_then(|r| r.first())
        .and_then(Value::as_str)
        .ok_or_else(|| graph_error("missing live state"))?;
    Ok(Some(serde_json::from_str(json).map_err(graph_error)?))
}

pub fn save_live(path: &Path, state: &crate::live_sessions::LiveState) -> Result<()> {
    let db = GrafeoDB::new_in_memory();
    db.create_node_with_props(
        &["LiveState"],
        [(
            "record",
            Value::from(serde_json::to_string(state).map_err(graph_error)?),
        )],
    );
    for session in state.sessions.values() {
        let parent = db.create_node_with_props(
            &["DesignSession"],
            [
                ("id", Value::from(session.id.as_str())),
                ("chatId", Value::from(session.chat_id.as_str())),
            ],
        );
        for task in session.tasks.values() {
            let node = db.create_node_with_props(
                &["LiveTask"],
                [
                    ("id", Value::from(task.id.as_str())),
                    (
                        "nodeRef",
                        task.node_ref
                            .as_deref()
                            .map(Value::from)
                            .unwrap_or(Value::Null),
                    ),
                    (
                        "record",
                        Value::from(serde_json::to_string(task).map_err(graph_error)?),
                    ),
                ],
            );
            db.create_edge(parent, node, "HAS_TASK");
        }
    }
    fs::create_dir_all(
        path.parent()
            .ok_or_else(|| graph_error("invalid workflow path"))?,
    )?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(&db.export_snapshot().map_err(graph_error)?)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| graph_error(e.error))?;
    Ok(())
}
