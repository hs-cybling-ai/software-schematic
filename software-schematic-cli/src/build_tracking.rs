//! Execution detail is subordinate to existing scope, permission and claim authority.
use crate::delivery_protocol::{
    BuildControlAction as A, BuildGuidance, BuildPlanRecord, BuildStepResult, BuildWorkItemState,
};

/// Validate persisted records as well as mutation inputs during legacy loading.
pub fn validate(record: &BuildPlanRecord) -> Result<(), String> {
    let t = &record.progress.execution.tracking;
    if t.steps.len() > 1024
        || t.results.len() > t.steps.len()
        || t.active_steps.len() > 4
        || t.active_steps
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != t.active_steps.len()
        || t.step_activities.len() > t.steps.len()
        || t.step_activities.iter().any(|(id, a)| {
            !t.steps.iter().any(|s| &s.id == id) || (!a.text.is_empty() && !safe_activity(&a.text))
        })
        || t.guidance.len() > 128
        || t.activity.as_ref().is_some_and(|s| !safe_activity(s))
    {
        return Err("invalid or oversized execution tracking".into());
    }
    let mut known = std::collections::BTreeSet::new();
    for step in &t.steps {
        if !bounded(&step.id, 128)
            || known.contains(&step.id)
            || !bounded(&step.label, 256)
            || !valid_paths(step)
            || !bounded(&step.outcome, 4096)
            || step.checks.is_empty()
            || step.checks.len() > 32
            || step.checks.iter().any(|c| !bounded(c, 256))
            || step
                .checks
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != step.checks.len()
            || step.depends_on.len() > 128
            || step.depends_on.iter().any(|id| !known.contains(id))
            || step
                .work_item_id
                .as_ref()
                .is_some_and(|id| !record.progress.work_item_states.contains_key(id))
        {
            return Err("invalid execution step definition or dependency".into());
        }
        known.insert(step.id.clone());
    }
    for (id, result) in &t.results {
        let step = t
            .steps
            .iter()
            .find(|s| &s.id == id)
            .ok_or("result references missing step")?;
        if !["pending", "active", "complete", "failed", "skipped"].contains(&result.state.as_str())
            || result.checks.len() > 32
            || result.checks.iter().any(|(c, v)| {
                !step.checks.contains(c) || !["passed", "failed"].contains(&v.as_str())
            })
            || result.diagnostic.as_ref().is_some_and(|s| s.len() > 4096)
            || (result.state == "complete"
                && (result.skip_requested
                    || step
                        .checks
                        .iter()
                        .any(|c| result.checks.get(c).is_none_or(|v| v != "passed"))))
            || (result.state == "active" && !active_ids(t).contains(id))
        {
            return Err("invalid execution result".into());
        }
    }
    for id in &active_ids(t) {
        let step = t
            .steps
            .iter()
            .find(|s| &s.id == id)
            .ok_or("active step missing")?;
        if step.work_item_id.as_deref() != owner(record)
            || t.results.get(id).is_none_or(|r| r.state != "active")
            || (step.work_item_id.is_none() && t.finalization_token.is_none())
        {
            return Err("active step does not match execution authority".into());
        }
    }
    let live = active_ids(t);
    for (index, id) in live.iter().enumerate() {
        for other in &live[index + 1..] {
            let a = t
                .steps
                .iter()
                .find(|s| &s.id == id)
                .ok_or("active step missing")?;
            let b = t
                .steps
                .iter()
                .find(|s| &s.id == other)
                .ok_or("active step missing")?;
            if !compatible(a, b) {
                return Err("parallel active steps have overlapping or unbounded writes".into());
            }
        }
    }
    let mut guidance_ids = std::collections::BTreeSet::new();
    for g in &t.guidance {
        if !bounded(&g.id, 128)
            || !guidance_ids.insert(&g.id)
            || !bounded(&g.text, 4096)
            || ![
                "pending",
                "acknowledged",
                "rejected",
                "replanningRequired",
                "superseded",
            ]
            .contains(&g.status.as_str())
            || g.work_item_id
                .as_ref()
                .is_some_and(|id| !record.progress.work_item_states.contains_key(id))
            || (g.work_item_id.is_none() && g.step_id.is_none())
            || g.step_id.as_ref().is_some_and(|id| {
                !t.steps
                    .iter()
                    .any(|s| &s.id == id && s.work_item_id == g.work_item_id)
            })
        {
            return Err("invalid task guidance".into());
        }
    }
    Ok(())
}
pub fn readable_step_label(label: &str) -> bool {
    label.split_whitespace().count() >= 2
        && !label.contains("urn:")
        && !label.split_whitespace().any(|word| word.contains('_'))
}
fn safe_activity(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    bounded(text, 512)
        && !text.chars().any(char::is_control)
        && ![
            "daemontoken=",
            "authorization:",
            "bearer ",
            "password=",
            "api_key=",
            "https://",
            "http://",
        ]
        .iter()
        .any(|key| lower.contains(key))
}

fn active_ids(t: &crate::delivery_protocol::BuildTracking) -> Vec<String> {
    let mut ids = t.active_steps.clone();
    if let Some(id) = &t.active_step {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}
fn valid_paths(step: &crate::delivery_protocol::BuildStep) -> bool {
    step.write_paths.len() <= 64
        && step.read_paths.len() <= 64
        && (!step.parallel || !step.read_only || !step.read_paths.is_empty())
        && (!step.read_only || step.write_paths.is_empty())
        && (!step.parallel || step.read_only || !step.write_paths.is_empty())
        && step.write_paths.iter().chain(&step.read_paths).all(|p| {
            !p.is_empty()
                && p.len() <= 512
                && !p.contains(['*', '?', '\\'])
                && !std::path::Path::new(p).is_absolute()
                && std::path::Path::new(p)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
        })
}
fn paths_overlap(a: &str, b: &str) -> bool {
    let normalize = |p: &str| {
        std::path::Path::new(p)
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect::<Vec<_>>()
            .join("/")
    };
    let a = normalize(a);
    let b = normalize(b);
    a == b
        || a.strip_prefix(&b).is_some_and(|s| s.starts_with('/'))
        || b.strip_prefix(&a).is_some_and(|s| s.starts_with('/'))
}
fn compatible(
    a: &crate::delivery_protocol::BuildStep,
    b: &crate::delivery_protocol::BuildStep,
) -> bool {
    a.parallel
        && b.parallel
        && valid_paths(a)
        && valid_paths(b)
        && !a.write_paths.iter().any(|a| {
            b.write_paths
                .iter()
                .chain(&b.read_paths)
                .any(|b| paths_overlap(a, b))
        })
        && !b
            .write_paths
            .iter()
            .any(|b| a.read_paths.iter().any(|a| paths_overlap(a, b)))
}

pub fn worker_action(a: &A) -> bool {
    matches!(
        a,
        A::PublishSteps { .. }
            | A::StartStep { .. }
            | A::ReportStep { .. }
            | A::Activity { .. }
            | A::AcknowledgeGuidance { .. }
    )
}
fn bounded(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.contains('\0')
}
fn owner(record: &BuildPlanRecord) -> Option<&str> {
    record
        .progress
        .active_claim
        .as_ref()
        .map(|c| c.work_item_id.as_str())
}
fn authority(record: &BuildPlanRecord) -> Result<(), String> {
    record.execution_allowed()?;
    if record.progress.execution.tracking.guidance.iter().any(|g| {
        g.work_item_id.as_deref() == owner(record)
            && g.status != "acknowledged"
            && g.status != "superseded"
    }) {
        return Err("acknowledge or resolve current task guidance before continuing".into());
    }
    if let Some(id) = owner(record) {
        let item = record
            .manifest
            .work_items
            .iter()
            .find(|i| i.work_item_id == id)
            .ok_or("missing parent")?;
        if !record.modification_authorized(item) {
            return Err("task modification permission required".into());
        }
    } else if record
        .progress
        .execution
        .tracking
        .finalization_token
        .is_none()
    {
        return Err("begin finalization before reporting final checks".into());
    }
    Ok(())
}
pub fn require_steps_complete(
    record: &BuildPlanRecord,
    parent: Option<&str>,
) -> Result<(), String> {
    if !record.progress.execution.tracking.required {
        return Ok(());
    }
    // Legacy records retain readable history, but new execution must prepare steps.
    let steps: Vec<_> = record
        .progress
        .execution
        .tracking
        .steps
        .iter()
        .filter(|s| s.work_item_id.as_deref() == parent)
        .collect();
    if steps.is_empty()
        || steps.iter().any(|s| {
            record
                .progress
                .execution
                .tracking
                .results
                .get(&s.id)
                .is_none_or(|r| r.state != "complete" || r.skip_requested)
        })
    {
        return Err("prepare and verify every required execution step before completion".into());
    }
    if record.progress.execution.tracking.guidance.iter().any(|g| {
        g.work_item_id.as_deref() == parent
            && g.status != "acknowledged"
            && g.status != "superseded"
    }) {
        return Err("resolve task guidance before completion".into());
    }
    Ok(())
}
/// A skipped prerequisite blocks its dependents, not independent sibling steps.
pub fn waiting_on_skips(record: &BuildPlanRecord, parent: &str) -> bool {
    let t = &record.progress.execution.tracking;
    let steps: Vec<_> = t
        .steps
        .iter()
        .filter(|s| s.work_item_id.as_deref() == Some(parent))
        .collect();
    let skipped = steps
        .iter()
        .any(|s| t.results.get(&s.id).is_some_and(|r| r.skip_requested));
    skipped
        && !steps.iter().any(|s| {
            t.results
                .get(&s.id)
                .is_none_or(|r| !r.skip_requested && r.state != "complete")
                && s.depends_on
                    .iter()
                    .all(|d| t.results.get(d).is_some_and(|r| r.state == "complete"))
        })
}

pub fn checkpoint(record: &mut BuildPlanRecord) {
    let stop = record.progress.execution.pause_requested
        || record.progress.active_claim.as_ref().is_some_and(|c| {
            record
                .progress
                .execution
                .disabled_tasks
                .contains(&c.work_item_id)
        });
    let ids = active_ids(&record.progress.execution.tracking);
    let skipped = ids.iter().any(|id| {
        record
            .progress
            .execution
            .tracking
            .results
            .get(id)
            .is_some_and(|r| r.skip_requested)
    });
    if stop || skipped {
        let t = &mut record.progress.execution.tracking;
        for id in ids {
            let r = t.results.entry(id).or_default();
            r.state = if r.skip_requested {
                "skipped"
            } else {
                "pending"
            }
            .into();
        }
        t.active_steps.clear();
        t.active_step = None;
        t.step_started_at_epoch_ms = None;
    }
}
pub fn apply(
    record: &mut BuildPlanRecord,
    action: A,
    now: u128,
    token: String,
) -> Result<&'static str, String> {
    match action {
        A::BeginFinalization => {
            record.execution_allowed()?;
            if record.progress.active_claim.is_some()
                || record
                    .progress
                    .execution
                    .tracking
                    .finalization_token
                    .is_some()
                || record
                    .progress
                    .work_item_states
                    .values()
                    .any(|s| *s != BuildWorkItemState::Complete)
            {
                return Err(
                    "finalization requires all work items complete and no active worker".into(),
                );
            }
            record.progress.execution.acknowledged_revision =
                record.progress.execution.control_revision;
            record.progress.execution.tracking.finalization_token = Some(token);
            record.progress.execution.tracking.activity =
                Some("Preparing final verification tasks".into());
            record.progress.execution.tracking.phase =
                Some(crate::delivery_protocol::BuildActivityPhase::Preparing);
            record.progress.execution.tracking.phase_started_at_epoch_ms = Some(now);
            record
                .progress
                .execution
                .tracking
                .activity_updated_at_epoch_ms = Some(now);
            record.progress.execution.last_contact_epoch_ms = Some(now);
            Ok("finalizationStarted")
        }
        A::EditPlannedSteps { upsert, remove } => {
            if upsert.len() + remove.len() == 0 || upsert.len() + remove.len() > 128 {
                return Err("edit 1–128 planned steps per revision".into());
            }
            let mut touched = std::collections::BTreeSet::new();
            if upsert
                .iter()
                .map(|s| &s.id)
                .chain(&remove)
                .any(|id| !touched.insert(id.clone()))
            {
                return Err("each step ID may appear only once in an edit".into());
            }
            let active_owner = owner(record).map(str::to_owned);
            let tracking = &mut record.progress.execution.tracking;
            let editable_parent = |parent: Option<&str>| match parent {
                Some(id) => {
                    active_owner.as_deref() != Some(id)
                        && record
                            .progress
                            .work_item_states
                            .get(id)
                            .is_some_and(|state| *state != BuildWorkItemState::Complete)
                }
                None => tracking.finalization_token.is_none(),
            };
            for id in &touched {
                if let Some(step) = tracking.steps.iter().find(|s| &s.id == id) {
                    if !editable_parent(step.work_item_id.as_deref())
                        || tracking.results.contains_key(id)
                        || tracking
                            .guidance
                            .iter()
                            .any(|g| g.step_id.as_ref() == Some(id))
                    {
                        return Err("checkpoint the worker first; steps with recorded execution or guidance are protected".into());
                    }
                } else if remove.contains(id) {
                    return Err("cannot remove an unknown step".into());
                }
            }
            for step in &upsert {
                if !editable_parent(step.work_item_id.as_deref())
                    || !readable_step_label(&step.label)
                    || tracking
                        .steps
                        .iter()
                        .any(|old| old.id == step.id && old.work_item_id != step.work_item_id)
                {
                    return Err("planned steps require readable labels and an inactive, incomplete owner; existing IDs cannot change owner".into());
                }
            }
            for step in &upsert {
                for dependency in &step.depends_on {
                    let prerequisite = upsert
                        .iter()
                        .chain(&tracking.steps)
                        .find(|other| &other.id == dependency && !remove.contains(&other.id));
                    if prerequisite.is_none_or(|other| other.work_item_id != step.work_item_id) {
                        return Err("planned step dependencies must stay within one work item or finalization; the manifest orders work items".into());
                    }
                }
            }
            tracking.steps.retain(|step| !remove.contains(&step.id));
            for step in upsert {
                if let Some(old) = tracking.steps.iter_mut().find(|old| old.id == step.id) {
                    *old = step;
                } else {
                    tracking.steps.push(step);
                }
            }
            for step in tracking
                .steps
                .iter()
                .filter(|step| touched.contains(&step.id))
            {
                if tracking.steps.iter().any(|other| {
                    other.id != step.id
                        && other.work_item_id == step.work_item_id
                        && other.label.trim().eq_ignore_ascii_case(step.label.trim())
                }) {
                    return Err(
                        "give each planned step a distinct outcome label within its work item"
                            .into(),
                    );
                }
            }
            validate(record)?;
            Ok("plannedStepsEdited")
        }
        A::PublishSteps { steps } => {
            authority(record)?;
            if steps.is_empty() || steps.len() > 128 {
                return Err("publish 1–128 bounded steps".into());
            }
            let parent = owner(record).map(str::to_owned);
            let tracking = &record.progress.execution.tracking;
            if tracking.active_step.is_some() {
                return Err("finish or checkpoint active step before refining".into());
            }
            let mut known: std::collections::BTreeSet<String> =
                tracking.steps.iter().map(|s| s.id.clone()).collect();
            if known.len() + steps.len() > 1024 {
                return Err("execution step limit exceeded".into());
            }
            for step in &steps {
                if step.work_item_id != parent
                    || !bounded(&step.id, 128)
                    || known.contains(&step.id)
                    || !bounded(&step.label, 256)
                    || !readable_step_label(&step.label)
                    || !valid_paths(step)
                    || !bounded(&step.outcome, 4096)
                    || step.checks.is_empty()
                    || step.checks.len() > 32
                    || step.checks.iter().any(|c| !bounded(c, 256))
                    || step
                        .checks
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != step.checks.len()
                    || step.depends_on.len() > 128
                    || step.depends_on.iter().any(|d| !known.contains(d))
                {
                    return Err("steps require readable names, stable IDs, bounded outcomes/checks, focused ownership, earlier dependencies, and explicit read/write boundaries for parallel work".into());
                }
                known.insert(step.id.clone());
            }
            record.progress.execution.tracking.steps.extend(steps);
            Ok("stepsPublished")
        }
        A::StartStep { step_id } => {
            authority(record)?;
            let tracking = &record.progress.execution.tracking;
            let step = tracking
                .steps
                .iter()
                .find(|s| s.id == step_id)
                .ok_or("step not found")?;
            if step.work_item_id.as_deref() != owner(record)
                || active_ids(tracking).len() >= 4
                || active_ids(tracking).iter().any(|id| {
                    tracking
                        .steps
                        .iter()
                        .find(|s| &s.id == id)
                        .is_none_or(|other| !compatible(step, other))
                })
                || active_ids(tracking).contains(&step_id)
                || tracking
                    .results
                    .get(&step_id)
                    .is_some_and(|r| r.skip_requested || r.state == "complete")
                || step.depends_on.iter().any(|d| {
                    tracking
                        .results
                        .get(d)
                        .is_none_or(|r| r.state != "complete")
                })
            {
                return Err("step is not eligible under the current claim".into());
            }
            let tracking = &mut record.progress.execution.tracking;
            tracking.results.entry(step_id.clone()).or_default().state = "active".into();
            if tracking.active_steps.is_empty() {
                if let Some(id) = &tracking.active_step {
                    tracking.active_steps.push(id.clone());
                }
            }
            tracking.active_steps.push(step_id.clone());
            tracking.step_activities.insert(
                step_id.clone(),
                crate::delivery_protocol::BuildStepActivity {
                    phase: Some(crate::delivery_protocol::BuildActivityPhase::Preparing),
                    text: "Preparing the selected task".into(),
                    phase_started_at_epoch_ms: Some(now),
                    reported_at_epoch_ms: Some(now),
                    started_at_epoch_ms: Some(now),
                },
            );
            tracking.active_step = Some(step_id);
            tracking.step_started_at_epoch_ms = Some(now);
            tracking.activity = Some("Preparing the selected task".into());
            tracking.phase = Some(crate::delivery_protocol::BuildActivityPhase::Preparing);
            tracking.phase_started_at_epoch_ms = Some(now);
            tracking.activity_updated_at_epoch_ms = Some(now);
            Ok("stepStarted")
        }
        A::ReportStep {
            step_id,
            checks,
            diagnostic,
        } => {
            authority(record)?;
            let tracking = &record.progress.execution.tracking;
            let step = tracking
                .steps
                .iter()
                .find(|s| s.id == step_id)
                .ok_or("step not found")?;
            if step.work_item_id.as_deref() != owner(record)
                || !active_ids(tracking).contains(&step_id)
                || checks.len() > 32
                || checks.iter().any(|(k, v)| {
                    !step.checks.contains(k) || !["passed", "failed"].contains(&v.as_str())
                })
                || diagnostic.as_ref().is_some_and(|s| s.len() > 4096)
            {
                return Err("result must match the active step and declared checks".into());
            }
            let complete = step
                .checks
                .iter()
                .all(|c| checks.get(c).is_some_and(|v| v == "passed"));
            let activity = if complete {
                "Task verification passed"
            } else {
                "Task verification failed"
            }
            .to_owned();
            let tracking = &mut record.progress.execution.tracking;
            tracking.activity = Some(activity);
            tracking.phase = Some(crate::delivery_protocol::BuildActivityPhase::Waiting);
            tracking.phase_started_at_epoch_ms = Some(now);
            tracking.activity_updated_at_epoch_ms = Some(now);
            tracking.results.insert(
                step_id.clone(),
                BuildStepResult {
                    state: if complete { "complete" } else { "failed" }.into(),
                    checks,
                    diagnostic,
                    skip_requested: false,
                },
            );
            tracking.active_steps.retain(|id| id != &step_id);
            tracking.active_step = tracking.active_steps.last().cloned();
            tracking.step_started_at_epoch_ms = tracking
                .active_step
                .as_ref()
                .and_then(|id| tracking.step_activities.get(id))
                .and_then(|a| a.started_at_epoch_ms);
            if let Some(a) = tracking.step_activities.get_mut(&step_id) {
                a.phase = Some(crate::delivery_protocol::BuildActivityPhase::Waiting);
                a.reported_at_epoch_ms = Some(now);
                a.text = "Verification recorded".into();
            }
            Ok("stepResult")
        }
        A::Activity {
            text,
            phase,
            step_id,
        } => {
            let active = active_ids(&record.progress.execution.tracking);
            let target = step_id.or_else(|| (active.len() == 1).then(|| active[0].clone()));
            if active.len() > 1 && target.is_none() {
                return Err("report stepId for parallel activity".into());
            }
            if target.as_ref().is_some_and(|id| !active.contains(id)) {
                return Err("activity must target a started step".into());
            }
            let phase = phase.ok_or("report an explicit activity phase: clarifying, authoring, testing, reviewing, publishing, preparing, or waiting")?;
            if phase == crate::delivery_protocol::BuildActivityPhase::Authoring
                && target.as_ref().is_some_and(|id| {
                    record
                        .progress
                        .execution
                        .tracking
                        .steps
                        .iter()
                        .any(|s| &s.id == id && s.read_only)
                })
            {
                return Err("read-only parallel tasks cannot author source files".into());
            }
            if matches!(
                phase,
                crate::delivery_protocol::BuildActivityPhase::Authoring
                    | crate::delivery_protocol::BuildActivityPhase::Testing
            ) {
                authority(record)?;
                if record.progress.execution.tracking.active_step.is_none() {
                    return Err(
                        "start the visible execution step before authoring or testing".into(),
                    );
                }
            }
            if record.progress.execution.tracking.phase != Some(phase) {
                record.progress.execution.tracking.phase_started_at_epoch_ms = Some(now);
            }
            record.progress.execution.tracking.phase = Some(phase);
            record
                .progress
                .execution
                .tracking
                .activity_updated_at_epoch_ms = Some(now);
            if !safe_activity(&text) {
                return Err("activity must be a factual summary of 1–512 bytes, without secrets or tool output".into());
            }
            if let Some(id) = target {
                let a = record
                    .progress
                    .execution
                    .tracking
                    .step_activities
                    .entry(id)
                    .or_default();
                if a.phase != Some(phase) {
                    a.phase_started_at_epoch_ms = Some(now);
                }
                a.phase = Some(phase);
                a.reported_at_epoch_ms = Some(now);
                a.text = text.clone();
            }
            record.progress.execution.tracking.activity = Some(text);
            Ok("activity")
        }
        A::SkipStep { step_id, skipped } => {
            let tracking = &mut record.progress.execution.tracking;
            let step = tracking
                .steps
                .iter()
                .find(|s| s.id == step_id)
                .ok_or("step not found")?;
            if step.work_item_id.is_none() {
                return Err("required finalization cannot be skipped".into());
            }
            let is_active = active_ids(tracking).contains(&step_id);
            let result = tracking.results.entry(step_id.clone()).or_default();
            if result.state == "complete" {
                return Err("completed steps cannot be skipped".into());
            }
            result.skip_requested = skipped;
            if !is_active {
                result.state = if skipped { "skipped" } else { "pending" }.into();
            }
            record.progress.execution.control_revision += 1;
            Ok("stepSkipChanged")
        }
        A::Guide {
            work_item_id,
            step_id,
            text,
        } => {
            if !bounded(&text, 4096)
                || record.progress.execution.tracking.guidance.len() >= 128
                || work_item_id.as_ref().is_some_and(|id| {
                    !record.progress.work_item_states.contains_key(id)
                        || record.progress.work_item_states[id] == BuildWorkItemState::Complete
                })
                || (work_item_id.is_none() && step_id.is_none())
            {
                return Err("guidance must target unfinished work and contain 1–4096 bytes".into());
            }
            if let Some(id) = &step_id {
                let t = &record.progress.execution.tracking;
                if !t
                    .steps
                    .iter()
                    .any(|s| &s.id == id && s.work_item_id == work_item_id)
                    || t.results.get(id).is_some_and(|r| r.state == "complete")
                {
                    return Err("guidance step/parent mismatch".into());
                }
            }
            for prior in &mut record.progress.execution.tracking.guidance {
                if prior.work_item_id == work_item_id
                    && prior.step_id == step_id
                    && prior.status != "acknowledged"
                {
                    prior.status = "superseded".into();
                }
            }
            record
                .progress
                .execution
                .tracking
                .guidance
                .push(BuildGuidance {
                    id: format!("g-{}", record.progress.progress_revision + 1),
                    work_item_id,
                    step_id,
                    text,
                    status: "pending".into(),
                });
            record.progress.execution.control_revision += 1;
            Ok("guidanceSaved")
        }
        A::AcknowledgeGuidance {
            guidance_id,
            status,
        } => {
            if !["acknowledged", "rejected", "replanningRequired"].contains(&status.as_str()) {
                return Err("invalid guidance outcome".into());
            }
            let parent = owner(record).map(str::to_owned);
            let guidance = record
                .progress
                .execution
                .tracking
                .guidance
                .iter_mut()
                .find(|g| g.id == guidance_id)
                .ok_or("guidance not found")?;
            if guidance.work_item_id != parent || guidance.status != "pending" {
                return Err("guidance must match current claim and pending revision".into());
            }
            guidance.status = status;
            Ok("guidanceAcknowledged")
        }
        _ => Err("unsupported tracking action".into()),
    }
}
