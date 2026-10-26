//! Dependency groups: owned docs stay with their object; compositions stay with their linkage.
use crate::{
    assistant::{self, AssistantPlan, AssistantRequest},
    composition_folder_for_name,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn object(op: &Value) -> Option<&str> {
    [
        "nodeId",
        "elementId",
        "edgeId",
        "participantId",
        "flowId",
        "connectionId",
    ]
    .into_iter()
    .find_map(|f| op[f].as_str())
}
fn created(op: &Value) -> bool {
    matches!(
        op["type"].as_str().unwrap_or(""),
        "add_flow_node"
            | "add_plan_item"
            | "add_participant"
            | "add_bpmn_element"
            | "connect_sequence_flow"
            | "connect_message_flow"
            | "connect_bpmn"
            | "connect_cmmn"
    )
}
fn process_path(name: &str) -> Option<String> {
    composition_folder_for_name(name)
        .ok()
        .map(|p| format!("{}/main.bpmn", p.to_string_lossy().replace('\\', "/")))
}

pub fn groups(plan: &AssistantPlan, active: &str) -> Vec<Vec<Value>> {
    let mut linked = BTreeMap::new();
    for op in &plan.operations {
        if op["type"] == "set_process_reference" {
            if let (Some(id), Some(name)) = (op["nodeId"].as_str(), op["qualifiedName"].as_str()) {
                if let Some(path) = process_path(name) {
                    linked.insert(id.to_owned(), path);
                }
            }
        }
    }
    let mut keys: Vec<String> = vec![];
    let mut groups: Vec<Vec<Value>> = vec![];
    for (index, op) in plan.operations.iter().enumerate() {
        let path = op["diagramPath"].as_str().unwrap_or(active);
        let key = if matches!(op["type"].as_str(), Some("create_process" | "open_process")) {
            format!(
                "process:{}",
                op["qualifiedName"]
                    .as_str()
                    .and_then(process_path)
                    .unwrap_or_else(|| format!("invalid-{index}"))
            )
        } else if let Some(child) = object(op)
            .filter(|_| path == active)
            .and_then(|id| linked.get(id))
        {
            format!("process:{child}")
        } else if let Some(id) = object(op) {
            format!("object:{path}:{id}")
        } else {
            format!("operation:{index}")
        };
        if let Some(i) = keys.iter().position(|k| k == &key) {
            groups[i].push(op.clone());
        } else {
            keys.push(key);
            groups.push(vec![op.clone()]);
        }
    }
    // Stable dependency order; unresolved references will be rejected by preflight.
    let creators: BTreeMap<String, usize> = groups
        .iter()
        .enumerate()
        .flat_map(|(i, g)| {
            g.iter()
                .filter(|op| created(op))
                .filter_map(move |op| object(op).map(|id| (id.into(), i)))
        })
        .collect();
    let process_owners: BTreeMap<String, usize> = keys
        .iter()
        .enumerate()
        .filter_map(|(i, key)| {
            key.strip_prefix("process:")
                .map(|path| (path.to_owned(), i))
        })
        .collect();
    let deps: Vec<BTreeSet<usize>> = groups
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let mut dependencies: BTreeSet<usize> = g
                .iter()
                .flat_map(|op| {
                    ["parentId", "attachToId", "sourceId", "targetId"]
                        .into_iter()
                        .filter_map(|field| op[field].as_str())
                        .filter_map(|id| creators.get(id).copied())
                })
                .filter(|j| *j != i)
                .collect();
            for op in g {
                if let Some(owner) = op["diagramPath"]
                    .as_str()
                    .and_then(|path| process_owners.get(path))
                {
                    if *owner != i {
                        dependencies.insert(*owner);
                    }
                }
            }
            dependencies
        })
        .collect();
    let mut done = BTreeSet::new();
    let mut ordered = vec![];
    while done.len() < groups.len() {
        let next = (0..groups.len())
            .find(|i| !done.contains(i) && deps[*i].is_subset(&done))
            .unwrap_or_else(|| (0..groups.len()).find(|i| !done.contains(i)).unwrap());
        done.insert(next);
        ordered.push(groups[next].clone());
    }
    ordered
}

/// Global safety guards are never salvaged. Only valid, independently executable groups survive.
pub fn valid_subset(plan: &AssistantPlan, request: &AssistantRequest) -> Option<AssistantPlan> {
    if plan.operations.iter().any(|op| {
        op["diagramPath"].as_str().is_some_and(|path| {
            path.starts_with('/')
                || path.contains('\\')
                || path
                    .split('/')
                    .any(|part| part.is_empty() || matches!(part, "." | ".."))
        })
    }) {
        return None;
    }
    let initial = assistant::preflight_plan(plan, request);
    if initial.iter().any(|d| {
        !d.repairable
            || matches!(
                d.code.as_str(),
                "invalidCorrelation" | "operationLimitExceeded" | "staleOrInvalidCorrelation"
            )
    }) {
        return None;
    }
    let mut partial = request.clone();
    partial.prompt = "Draw the valid partial design slice".into();
    let mut accepted = plan.clone();
    accepted.operations.clear();
    for group in groups(
        plan,
        request.snapshot["diagramPath"].as_str().unwrap_or_default(),
    ) {
        let mut candidate = accepted.clone();
        candidate.operations.extend(group);
        if assistant::preflight_plan(&candidate, &partial).is_empty() {
            accepted = candidate;
        }
    }
    if accepted.operations.is_empty() {
        return None;
    }
    accepted.warnings.push("Some objects could not be repaired and were skipped with their dependent operations. Their draft documentation is saved; retry from the current diagram.".into());
    Some(accepted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn bad_task_does_not_erase_valid_task_or_create_dangling_connection() {
        let request = AssistantRequest {
            request_id: "r".into(),
            prompt: "draw".into(),
            snapshot: json!({"version":assistant::SCHEMA_VERSION,"scope":"diagram","diagramKind":"bpmn","diagramPath":"main.bpmn","sourceRevision":"v","graph":{"nodes":[],"flows":[]}}),
            turns: vec![],
        };
        let plan = AssistantPlan {
            version: assistant::SCHEMA_VERSION.into(),
            request_id: "r".into(),
            source_revision: "v".into(),
            summary: "Draw".into(),
            assumptions: vec![],
            warnings: vec![],
            operations: vec![
                json!({"type":"add_flow_node","diagramPath":"main.bpmn","nodeId":"Good","bpmnType":"bpmn:Task","label":"Good","name":null,"x":200,"y":200}),
                json!({"type":"replace_node_markdown","diagramPath":"main.bpmn","nodeId":"Good","markdown":"Valid work"}),
                json!({"type":"add_flow_node","diagramPath":"main.bpmn","nodeId":"Bad","bpmnType":"bpmn:BadTask","label":"Bad","name":null,"x":400,"y":200}),
                json!({"type":"replace_node_markdown","diagramPath":"main.bpmn","nodeId":"Bad","markdown":"Keep this draft"}),
                json!({"type":"connect_sequence_flow","diagramPath":"main.bpmn","flowId":"Flow","sourceId":"Good","targetId":"Bad"}),
            ],
        };
        assert!(!assistant::preflight_plan(&plan, &request).is_empty());
        let subset = valid_subset(&plan, &request).unwrap();
        assert_eq!(subset.operations.len(), 2);
        assert!(assistant::preflight_plan(&subset, &request).is_empty());
        let mut unsafe_plan = plan.clone();
        unsafe_plan.operations[2]["rawXml"] = json!("unsafe");
        assert!(valid_subset(&unsafe_plan, &request).is_none());
    }
}
