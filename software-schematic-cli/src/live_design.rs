//! Typed, revision-checked design edits for chat-only use. No browser lease required.
#[path = "bpmn_layout.rs"]
mod layout;

use crate::{
    Error, Result,
    live_sessions::{LiveState, NodeInput},
};
use quick_xml::{
    Reader, Writer,
    events::{BytesStart, Event},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DesignRequest {
    pub session_id: String,
    #[serde(default)]
    pub scope_changes: BTreeMap<String, Vec<String>>,
    pub apply: bool,
    pub expected_revisions: BTreeMap<String, String>,
    pub changes: Vec<DesignChange>,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DesignChange {
    /// Restore standard event/gateway sizes and automatically route saved edges.
    ResetBpmnLayout {
        diagram_ref: String,
        #[serde(default)]
        reflow: bool,
    },
    ReconnectBpmnProcess {
        anchor_ref: String,
        diagram_path: String,
        expected_process_name: String,
    },
    CreateBpmnProcess {
        anchor_ref: String,
        qualified_name: String,
        system_name: String,
        configuration: String,
        steps: Vec<NewStep>,
        flows: Vec<NewFlow>,
    },
    RemoveNode {
        node_ref: String,
    },
    UpdateNode {
        node_ref: String,
        label: Option<String>,
        markdown: Option<String>,
    },
    SetNodeStatus {
        node_ref: String,
        open: bool,
    },
    AddBpmnPool {
        diagram_ref: String,
        pool_id: String,
        label: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    AddBpmnTask {
        parent_ref: String,
        node_id: String,
        label: String,
        markdown: String,
        x: f64,
        y: f64,
    },
    AddBpmnElement {
        parent_ref: String,
        node_id: String,
        bpmn_type: String,
        label: String,
        markdown: String,
        #[serde(default)]
        event_definitions: Vec<String>,
        x: f64,
        y: f64,
    },
    ConnectBpmnEdge {
        parent_ref: String,
        source_ref: String,
        target_ref: String,
        flow_id: String,
        label: String,
        bpmn_type: String,
    },
    ConnectBpmn {
        parent_ref: String,
        source_ref: String,
        target_ref: String,
        flow_id: String,
        label: String,
    },
}
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DesignOutline {
    pub node_name: String,
    pub scope_changes: Vec<String>,
}
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DesignResult {
    pub applied: bool,
    pub live_model_verified: bool,
    pub changes: Vec<DesignOutline>,
    pub documents: Vec<crate::delivery_protocol::DocumentRevision>,
}
struct Tag {
    name: String,
    id: Option<String>,
    attrs: Vec<(String, String)>,
    start: usize,
    open_end: usize,
    close_start: usize,
    end: usize,
    empty: bool,
}
fn error(text: &str) -> Error {
    Error::Message(text.into())
}
fn tags(xml: &str) -> Result<Vec<Tag>> {
    let mut reader = Reader::from_str(xml);
    let mut tags: Vec<Tag> = vec![];
    let mut stack = vec![];
    loop {
        let start = reader.buffer_position() as usize;
        let event = reader.read_event().map_err(|e| error(&e.to_string()))?;
        let end = reader.buffer_position() as usize;
        match event {
            Event::Start(ref t) | Event::Empty(ref t) => {
                let empty = matches!(event, Event::Empty(_));
                let name = String::from_utf8_lossy(t.name().as_ref()).into_owned();
                let attrs = t
                    .attributes()
                    .map(|a| {
                        let a = a.map_err(|e| error(&e.to_string()))?;
                        Ok((
                            String::from_utf8_lossy(a.key.as_ref()).into_owned(),
                            a.unescape_value()
                                .map_err(|e| error(&e.to_string()))?
                                .into_owned(),
                        ))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let id = attrs
                    .iter()
                    .find(|(k, _)| k == "id")
                    .map(|(_, v)| v.clone());
                let index = tags.len();
                tags.push(Tag {
                    name,
                    id,
                    attrs,
                    start,
                    open_end: end,
                    close_start: end,
                    end,
                    empty,
                });
                if !empty {
                    stack.push(index);
                }
            }
            Event::End(_) => {
                let index = stack
                    .pop()
                    .ok_or_else(|| error("invalid diagram nesting"))?;
                tags[index].close_start = start;
                tags[index].end = end;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(error("unclosed diagram element"));
    }
    Ok(tags)
}
fn find<'a>(tags: &'a [Tag], id: &str) -> Result<&'a Tag> {
    let mut matches = tags.iter().filter(|t| t.id.as_deref() == Some(id));
    let t = matches
        .next()
        .ok_or_else(|| error("diagram target not found"))?;
    if matches.next().is_some() {
        return Err(error("ambiguous diagram target"));
    }
    Ok(t)
}
fn opening(name: &str, attrs: &[(String, String)], empty: bool) -> Result<String> {
    let mut t = BytesStart::new(name);
    for (k, v) in attrs {
        t.push_attribute((k.as_str(), v.as_str()));
    }
    let mut writer = Writer::new(Vec::new());
    writer
        .write_event(if empty {
            Event::Empty(t)
        } else {
            Event::Start(t)
        })
        .map_err(Error::Io)?;
    String::from_utf8(writer.into_inner()).map_err(|e| error(&e.to_string()))
}
fn set_attributes(xml: &str, id: &str, values: &[(&str, &str)]) -> Result<String> {
    let list = tags(xml)?;
    let tag = find(&list, id)?;
    let mut attrs = tag.attrs.clone();
    for (key, value) in values {
        if let Some(a) = attrs.iter_mut().find(|(k, _)| {
            k == key
                || (!key.starts_with("xmlns:") && k.rsplit(':').next() == key.rsplit(':').next())
        }) {
            a.1 = (*value).into();
        } else {
            attrs.push(((*key).into(), (*value).into()));
        }
    }
    let mut next = xml.to_string();
    next.replace_range(
        tag.start..tag.open_end,
        &opening(&tag.name, &attrs, tag.empty)?,
    );
    Ok(next)
}
fn add_child(xml: &str, id: &str, child: &str) -> Result<String> {
    let list = tags(xml)?;
    let tag = find(&list, id)?;
    let mut next = xml.to_string();
    if tag.empty {
        next.replace_range(
            tag.start..tag.end,
            &format!(
                "{}{} </{}>",
                opening(&tag.name, &tag.attrs, false)?,
                child,
                tag.name
            ),
        );
    } else {
        next.insert_str(tag.close_start, child);
    }
    Ok(next)
}
fn node<'a>(state: &'a LiveState, id: &str) -> Result<&'a NodeInput> {
    state
        .nodes
        .get(id)
        .map(|n| &n.input)
        .ok_or_else(|| error("design target must be a current reachable canonical node"))
}
fn valid_id(id: &str) -> Result<()> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(error("use a simple unique element ID"));
    }
    Ok(())
}
fn documentation_path(n: &NodeInput) -> String {
    let parent = std::path::Path::new(&n.diagram).parent().unwrap();
    // Diagram entities read their overview from main.md; only child elements
    // use ID-bound documentation. Match the graph reader's canonical paths.
    if matches!(n.element_type.as_str(), "bpmn" | "cmmn") {
        return parent.join("main.md").to_string_lossy().replace('\\', "/");
    }
    parent
        .join("docs")
        .join(format!("{}.md", n.source_id))
        .to_string_lossy()
        .replace('\\', "/")
}
fn process_id(xml: &str, id: &str) -> Result<String> {
    let list = tags(xml)?;
    let tag = find(&list, id)?;
    match tag.name.rsplit(':').next().unwrap_or("") {
        "process" | "subProcess" => Ok(id.into()),
        "participant" => tag
            .attrs
            .iter()
            .find(|(k, _)| k == "processRef")
            .map(|(_, v)| v.clone())
            .ok_or_else(|| error("pool has no referenced process")),
        _ => list
            .iter()
            .filter(|parent| {
                matches!(
                    parent.name.rsplit(':').next(),
                    Some("process" | "subProcess")
                ) && parent.open_end <= tag.start
                    && parent.close_start >= tag.end
            })
            .min_by_key(|parent| parent.end - parent.start)
            .and_then(|parent| parent.id.clone())
            .ok_or_else(|| error("element has no containing BPMN process")),
    }
}
fn sequence_process(xml: &str, id: &str) -> Result<String> {
    let list = tags(xml)?;
    let element = find(&list, id)?;
    let kind = element.name.rsplit(':').next().unwrap_or("");
    if !(kind.ends_with("Task")
        || kind == "task"
        || kind.ends_with("Event")
        || kind.ends_with("Gateway")
        || matches!(kind, "callActivity" | "subProcess"))
    {
        return Err(error("sequence endpoints must be flow nodes"));
    }
    process_id(xml, id)
}
fn message_pool(xml: &str, id: &str) -> Result<String> {
    let list = tags(xml)?;
    let element = find(&list, id)?;
    if element.name.rsplit(':').next() == Some("participant") {
        return Ok(id.into());
    }
    let kind = element.name.rsplit(':').next().unwrap_or("");
    if !(kind.ends_with("Task")
        || kind == "task"
        || kind.ends_with("Event")
        || matches!(kind, "callActivity" | "subProcess"))
    {
        return Err(error(
            "message endpoints must be activities, events or pools",
        ));
    }

    let process = process_id(xml, id)?;
    let pools: Vec<_> = list
        .iter()
        .filter(|t| {
            t.name.rsplit(':').next() == Some("participant")
                && attribute(t, "processRef") == Some(process.as_str())
        })
        .collect();
    if pools.len() != 1 {
        return Err(error(
            "message endpoint must belong to one unambiguous pool",
        ));
    }
    pools[0]
        .id
        .clone()
        .ok_or_else(|| error("message endpoint pool has no ID"))
}
fn attr(name: &str, value: &str) -> (String, String) {
    (name.into(), value.into())
}
fn remove_element(xml: &str, id: &str) -> Result<String> {
    let list = tags(xml)?;
    let target = find(&list, id)?;
    if matches!(
        target.name.rsplit(':').next(),
        Some("definitions" | "process" | "case" | "casePlanModel")
    ) {
        return Err(error(
            "remove a modeled node or pool rather than the diagram root",
        ));
    }
    let mut ids: std::collections::BTreeSet<String> = list
        .iter()
        .filter(|t| t.start >= target.start && t.end <= target.end)
        .filter_map(|t| t.id.clone())
        .collect();
    let mut ranges = vec![(target.start, target.end)];
    if let Some(process) = attribute(target, "processRef") {
        if list
            .iter()
            .filter(|t| attribute(t, "processRef") == Some(process))
            .count()
            == 1
        {
            let process = find(&list, process)?;
            ranges.push((process.start, process.end));
            ids.extend(
                list.iter()
                    .filter(|t| t.start >= process.start && t.end <= process.end)
                    .filter_map(|t| t.id.clone()),
            );
        }
    }
    for t in &list {
        if attribute(t, "sourceRef").is_some_and(|r| ids.contains(r))
            || attribute(t, "targetRef").is_some_and(|r| ids.contains(r))
        {
            ranges.push((t.start, t.end));
            if let Some(id) = &t.id {
                ids.insert(id.clone());
            }
        }
    }
    for t in &list {
        if attribute(t, "bpmnElement")
            .or_else(|| attribute(t, "cmmnElementRef"))
            .is_some_and(|r| ids.contains(r))
        {
            ranges.push((t.start, t.end));
        }
        if matches!(t.name.rsplit(':').next(), Some("incoming" | "outgoing"))
            && ids.contains(xml[t.open_end..t.close_start].trim())
        {
            ranges.push((t.start, t.end));
        }
    }
    ranges.sort();
    let mut merged: Vec<(usize, usize)> = vec![];
    for (start, end) in ranges {
        if let Some(last) = merged.last_mut().filter(|last| start <= last.1) {
            last.1 = last.1.max(end);
        } else {
            merged.push((start, end));
        }
    }
    let mut next = xml.to_string();
    for (start, end) in merged.into_iter().rev() {
        next.replace_range(start..end, "");
    }
    Ok(next)
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewStep {
    pub name: String,
    pub markdown: String,
    pub kind: String,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewFlow {
    pub from: usize,
    pub to: usize,
    pub condition: String,
}
fn create_process(
    xml: &str,
    qualified_name: &str,
    system_name: &str,
    configuration: &str,
    steps: &[NewStep],
    flows: &[NewFlow],
) -> Result<(String, BTreeMap<String, String>)> {
    crate::validate_qualified_process_name(qualified_name)?;
    if system_name.trim().is_empty() || steps.len() > 64 || flows.len() > 128 {
        return Err(error("use a named system and a focused flow"));
    }
    let root_tags = tags(xml)?;
    let parent = root_tags
        .iter()
        .find(|t| t.name.rsplit(':').next() == Some("casePlanModel"))
        .and_then(|t| t.id.clone())
        .ok_or_else(|| error("a new flow needs an existing business-model case boundary"))?;
    let suffix = qualified_name.replace('.', "_");
    let definition = format!("ProcessTask_{suffix}");
    let item = format!("Plan_{suffix}");
    if root_tags
        .iter()
        .any(|t| t.id.as_deref() == Some(&definition) || t.id.as_deref() == Some(&item))
    {
        return Err(error(
            "this process is already linked; update its current nodes",
        ));
    }
    let task = opening(
        "cmmn:processTask",
        &[
            attr("xmlns:cmmn", "http://www.omg.org/spec/CMMN/20151109/MODEL"),
            attr("xmlns:ssw", "https://software-schematic.dev/schema/cmmn"),
            attr("id", &definition),
            attr("name", system_name),
            attr("ssw:architecturalName", qualified_name),
        ],
        true,
    )?;
    let plan = opening(
        "cmmn:planItem",
        &[
            attr("xmlns:cmmn", "http://www.omg.org/spec/CMMN/20151109/MODEL"),
            attr("id", &item),
            attr("definitionRef", &definition),
        ],
        true,
    )?;
    let mut root = add_child(xml, &parent, &(plan + &task))?;
    if let Some(diagram) = root_tags
        .iter()
        .find(|t| t.name.ends_with("CMMNDiagram"))
        .and_then(|t| t.id.clone())
    {
        let shape = opening(
            "cmmndi:CMMNShape",
            &[
                attr(
                    "xmlns:cmmndi",
                    "http://www.omg.org/spec/CMMN/20151109/CMMNDI",
                ),
                attr("id", &format!("Shape_{item}")),
                attr("cmmnElementRef", &item),
            ],
            false,
        )? + &opening(
            "dc:Bounds",
            &[
                attr("xmlns:dc", "http://www.omg.org/spec/CMMN/20151109/DC"),
                attr("x", "180"),
                attr("y", "150"),
                attr("width", "160"),
                attr("height", "90"),
            ],
            true,
        )? + "</cmmndi:CMMNShape>";
        root = add_child(&root, &diagram, &shape)?;
    }
    let folder = crate::composition_folder_for_name(qualified_name)?
        .to_string_lossy()
        .replace('\\', "/");
    let path = format!("{folder}/main.bpmn");
    let mut documents = BTreeMap::new();
    documents.insert(format!("{folder}/main.md"), format!("# {system_name}\n"));
    documents.insert(format!("{folder}/docs/System_1.md"), configuration.into());
    let mut process = opening(
        "bpmn:process",
        &[attr("id", "Process_1"), attr("name", system_name)],
        false,
    )?;
    let width = (steps.len().max(1) * 180 + 100) as f64;
    let mut di = opening(
        "bpmndi:BPMNShape",
        &[
            attr("id", "Shape_System_1"),
            attr("bpmnElement", "System_1"),
            attr("isHorizontal", "true"),
        ],
        false,
    )? + &opening(
        "dc:Bounds",
        &[
            attr("x", "40"),
            attr("y", "40"),
            attr("width", &width.to_string()),
            attr("height", "250"),
        ],
        true,
    )? + "</bpmndi:BPMNShape>";
    for (index, step) in steps.iter().enumerate() {
        if step.name.trim().is_empty()
            || !matches!(
                step.kind.as_str(),
                "task"
                    | "serviceTask"
                    | "userTask"
                    | "startEvent"
                    | "endEvent"
                    | "exclusiveGateway"
                    | "parallelGateway"
            )
        {
            return Err(error("each step needs a name and a supported BPMN kind"));
        }
        let id = format!("Step_{index}");
        process += &opening(
            &format!("bpmn:{}", step.kind),
            &[
                attr("id", &id),
                attr("name", &step.name),
                attr("ssw:implementationStatus", "open"),
            ],
            true,
        )?;
        documents.insert(format!("{folder}/docs/{id}.md"), step.markdown.clone());
        let x = 100. + index as f64 * 180.;
        di += &(opening(
            "bpmndi:BPMNShape",
            &[attr("id", &format!("Shape_{id}")), attr("bpmnElement", &id)],
            false,
        )? + &opening(
            "dc:Bounds",
            &[
                attr("x", &x.to_string()),
                attr("y", "120"),
                attr("width", "100"),
                attr("height", "80"),
            ],
            true,
        )? + "</bpmndi:BPMNShape>");
    }
    for (index, flow) in flows.iter().enumerate() {
        if flow.from >= steps.len() || flow.to >= steps.len() {
            return Err(error("flow references a missing named step"));
        }
        let id = format!("Flow_{index}");
        process += &opening(
            "bpmn:sequenceFlow",
            &[
                attr("id", &id),
                attr("name", &flow.condition),
                attr("sourceRef", &format!("Step_{}", flow.from)),
                attr("targetRef", &format!("Step_{}", flow.to)),
            ],
            true,
        )?;
        di += &(opening(
            "bpmndi:BPMNEdge",
            &[attr("id", &format!("Edge_{id}")), attr("bpmnElement", &id)],
            false,
        )? + &opening(
            "di:waypoint",
            &[
                attr("x", &(200. + flow.from as f64 * 180.).to_string()),
                attr("y", "160"),
            ],
            true,
        )? + &opening(
            "di:waypoint",
            &[
                attr("x", &(100. + flow.to as f64 * 180.).to_string()),
                attr("y", "160"),
            ],
            true,
        )? + "</bpmndi:BPMNEdge>");
    }
    process += "</bpmn:process>";
    let definitions = opening(
        "bpmn:definitions",
        &[
            attr("xmlns:bpmn", "http://www.omg.org/spec/BPMN/20100524/MODEL"),
            attr("xmlns:bpmndi", "http://www.omg.org/spec/BPMN/20100524/DI"),
            attr("xmlns:dc", "http://www.omg.org/spec/DD/20100524/DC"),
            attr("xmlns:di", "http://www.omg.org/spec/DD/20100524/DI"),
            attr("xmlns:ssw", "https://software-schematic.dev/schema/bpmn"),
            attr("id", "Definitions_1"),
            attr("targetNamespace", "https://software-schematic.dev/live"),
            attr("ssw:processName", qualified_name),
            attr("ssw:lifecycleVersion", "live-1"),
        ],
        false,
    )?;
    let pool = opening(
        "bpmn:collaboration",
        &[attr("id", "Collaboration_1")],
        false,
    )? + &opening(
        "bpmn:participant",
        &[
            attr("id", "System_1"),
            attr("name", system_name),
            attr("processRef", "Process_1"),
        ],
        true,
    )? + "</bpmn:collaboration>";
    let plane = opening("bpmndi:BPMNDiagram", &[attr("id", "Diagram_1")], false)?
        + &opening(
            "bpmndi:BPMNPlane",
            &[
                attr("id", "Plane_1"),
                attr("bpmnElement", "Collaboration_1"),
            ],
            false,
        )?
        + &di
        + "</bpmndi:BPMNPlane></bpmndi:BPMNDiagram>";
    documents.insert(
        path,
        definitions + &pool + &process + &plane + "</bpmn:definitions>",
    );
    Ok((root, documents))
}

pub async fn edit(
    runtime: &crate::project_runtime::ProjectRuntime,
    request: DesignRequest,
) -> Result<DesignResult> {
    if request.changes.is_empty() || request.changes.len() > 64 {
        return Err(error("supply 1–64 focused design changes"));
    }
    let layout_only = request
        .changes
        .iter()
        .all(|c| matches!(c, DesignChange::ResetBpmnLayout { .. }));
    let state = if layout_only {
        runtime.layout_state().await?
    } else {
        runtime.live_state().await?
    };
    let controller = state
        .sessions
        .get(&request.session_id)
        .ok_or_else(|| error("design changes require the current goal-driven controller session"))?
        .clone();
    let mut documents: BTreeMap<String, String> = BTreeMap::new();
    let mut guarded_documents: BTreeMap<String, String> = BTreeMap::new();
    let mut summaries: Vec<DesignOutline> = vec![];
    let mut affected_scopes = std::collections::BTreeSet::new();
    let mut structural_diagrams = std::collections::BTreeSet::new();
    for change in request.changes {
        let mut element_type = "bpmn:task".to_string();
        let mut definitions = Vec::new();
        let mut edge_type = "bpmn:sequenceFlow".to_string();
        let change = match change {
            DesignChange::AddBpmnElement {
                parent_ref,
                node_id,
                bpmn_type,
                label,
                markdown,
                event_definitions,
                x,
                y,
            } => {
                let manifest = crate::assistant::capability_manifest();
                let entry = manifest["bpmn"]["shapes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|entry| entry["type"] == bpmn_type)
                    .ok_or_else(|| error("unsupported BPMN element type"))?;
                if !matches!(
                    entry["category"].as_str(),
                    Some("activity" | "event" | "gateway")
                ) || bpmn_type == "bpmn:BoundaryEvent"
                {
                    return Err(error(
                        "this BPMN element requires a specialized host or parent operation",
                    ));
                }
                for definition in &event_definitions {
                    if !manifest["bpmn"]["eventDefinitions"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|v| v == definition)
                    {
                        return Err(error("unsupported BPMN event definition"));
                    }
                }
                if !event_definitions.is_empty() && entry["category"] != "event" {
                    return Err(error("event definitions require an event"));
                }
                let local = bpmn_type.trim_start_matches("bpmn:");
                element_type = format!("bpmn:{}{}", local[..1].to_ascii_lowercase(), &local[1..]);
                definitions = event_definitions;
                DesignChange::AddBpmnTask {
                    parent_ref,
                    node_id,
                    label,
                    markdown,
                    x,
                    y,
                }
            }
            DesignChange::ConnectBpmnEdge {
                parent_ref,
                source_ref,
                target_ref,
                flow_id,
                label,
                bpmn_type,
            } => {
                edge_type = match bpmn_type.as_str() {
                    "bpmn:SequenceFlow" => "bpmn:sequenceFlow",
                    "bpmn:MessageFlow" => "bpmn:messageFlow",
                    _ => return Err(error("unsupported BPMN edge type")),
                }
                .into();
                DesignChange::ConnectBpmn {
                    parent_ref,
                    source_ref,
                    target_ref,
                    flow_id,
                    label,
                }
            }
            other => other,
        };
        let n = match &change {
            DesignChange::CreateBpmnProcess { anchor_ref, .. }
            | DesignChange::ReconnectBpmnProcess { anchor_ref, .. } => node(&state, anchor_ref)?,
            DesignChange::UpdateNode { node_ref, .. }
            | DesignChange::RemoveNode { node_ref }
            | DesignChange::SetNodeStatus { node_ref, .. } => node(&state, node_ref)?,
            DesignChange::AddBpmnPool { diagram_ref, .. }
            | DesignChange::ResetBpmnLayout { diagram_ref, .. } => node(&state, diagram_ref)?,
            DesignChange::AddBpmnElement { .. } | DesignChange::ConnectBpmnEdge { .. } => {
                unreachable!()
            }
            DesignChange::AddBpmnTask { parent_ref, .. }
            | DesignChange::ConnectBpmn { parent_ref, .. } => node(&state, parent_ref)?,
        };
        if n.diagram.ends_with(".bpmn")
            && matches!(
                &change,
                DesignChange::RemoveNode { .. }
                    | DesignChange::AddBpmnPool { .. }
                    | DesignChange::AddBpmnTask { .. }
                    | DesignChange::ConnectBpmn { .. }
            )
        {
            structural_diagrams.insert(n.diagram.clone());
        }
        if matches!(&change, DesignChange::RemoveNode { .. }) && n.diagram.ends_with(".bpmn") {
            // The removed node cannot be rebound after publication. Evaluate its
            // surviving diagram scope so connection/removal changes stay traceable.
            let root = state
                .nodes
                .values()
                .find(|node| node.input.diagram == n.diagram && node.input.element_type == "bpmn")
                .ok_or_else(|| error("BPMN diagram scope is unavailable"))?;
            affected_scopes.insert(root.input.id.clone());
        } else if !matches!(&change, DesignChange::ResetBpmnLayout { .. }) {
            affected_scopes.insert(n.id.clone());
        }
        if !documents.contains_key(&n.diagram) {
            documents.insert(
                n.diagram.clone(),
                std::fs::read_to_string(runtime.app.resolve(&n.diagram, false)?)?,
            );
        }
        let node_name = match &change {
            DesignChange::CreateBpmnProcess { system_name, .. } => system_name.clone(),
            DesignChange::ReconnectBpmnProcess {
                expected_process_name,
                ..
            } => expected_process_name.clone(),
            DesignChange::AddBpmnTask { label, .. } | DesignChange::AddBpmnPool { label, .. } => {
                label.clone()
            }
            _ => n.label.clone(),
        };
        let mut details = request
            .scope_changes
            .get(&n.id)
            .cloned()
            .unwrap_or_default();
        match change {
            DesignChange::ResetBpmnLayout { reflow, .. } => {
                if !n.diagram.ends_with(".bpmn") {
                    return Err(error("resetBpmnLayout requires a BPMN diagram"));
                }
                let xml = documents.get_mut(&n.diagram).unwrap();
                *xml = if reflow {
                    let input = xml.clone();
                    tokio::task::spawn_blocking(move || layout::reflow(&input))
                        .await
                        .map_err(|e| error(&format!("BPMN layout worker failed: {e}")))??
                } else {
                    layout::reset(xml)?
                };
                details.push(if reflow { "Reflow the process left to right, reduce long and crossing edges, and retain default sizes, behavior, Markdown and statuses" } else { "Restore default event/gateway sizes and automatic edge routes and docking; preserve behavior, documentation and implementation status" }.into());
            }
            DesignChange::AddBpmnElement { .. } | DesignChange::ConnectBpmnEdge { .. } => {
                unreachable!()
            }
            DesignChange::CreateBpmnProcess {
                qualified_name,
                system_name,
                configuration,
                steps,
                flows,
                ..
            } => {
                if !n.diagram.ends_with(".cmmn") {
                    return Err(error(
                        "link a new process from the business-model CMMN boundary",
                    ));
                }
                let (root, created) = create_process(
                    &documents[&n.diagram],
                    &qualified_name,
                    &system_name,
                    &configuration,
                    &steps,
                    &flows,
                )?;
                documents.insert(n.diagram.clone(), root);
                for (path, content) in created {
                    if runtime.app.resolve(&path, true)?.exists() {
                        return Err(error(
                            "new flow would overwrite existing design; update that flow instead",
                        ));
                    }
                    if path.ends_with(".bpmn") {
                        structural_diagrams.insert(path.clone());
                    }
                    documents.insert(path, content);
                }
                details.push("Add this system's named flow to the business model".into());
                for step in steps {
                    let changes: Vec<_> = step
                        .markdown
                        .lines()
                        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
                        .take(3)
                        .map(str::to_string)
                        .collect();
                    summaries.push(DesignOutline {
                        node_name: step.name,
                        scope_changes: changes,
                    });
                }
            }
            DesignChange::ReconnectBpmnProcess {
                diagram_path,
                expected_process_name,
                ..
            } => {
                if !n.diagram.ends_with(".cmmn") || !diagram_path.ends_with(".bpmn") {
                    return Err(error(
                        "reconnect requires a reachable CMMN anchor and an existing BPMN target",
                    ));
                }
                crate::validate_qualified_process_name(&expected_process_name)?;
                let expected_path = format!(
                    "{}/main.bpmn",
                    crate::composition_folder_for_name(&expected_process_name)?
                        .to_string_lossy()
                        .replace('\\', "/")
                );
                if diagram_path != expected_path {
                    return Err(error(
                        "diagram path does not match the target process identity",
                    ));
                }
                let target_file = runtime.app.resolve(&diagram_path, false)?;
                let target_xml = std::fs::read_to_string(&target_file)
                    .map_err(|_| error("existing BPMN target was not found"))?;
                let target_tags = tags(&target_xml)?;
                let target_root = target_tags
                    .iter()
                    .find(|tag| tag.name.rsplit(':').next() == Some("definitions"))
                    .ok_or_else(|| error("BPMN target has no definitions"))?;
                if attribute(target_root, "processName") != Some(expected_process_name.as_str()) {
                    return Err(error("existing BPMN target has the wrong process identity"));
                }
                if target_tags.iter().any(|tag| {
                    attribute(tag, "architecturalName") == Some(expected_process_name.as_str())
                }) {
                    return Err(error("reconnect would create a composition cycle"));
                }
                let root_xml = documents.get_mut(&n.diagram).unwrap();
                let root_tags = tags(root_xml)?;
                if root_tags.iter().any(|tag| {
                    attribute(tag, "architecturalName") == Some(expected_process_name.as_str())
                }) {
                    return Err(error("this BPMN target is already connected"));
                }
                let parent = root_tags
                    .iter()
                    .find(|tag| tag.name.rsplit(':').next() == Some("casePlanModel"))
                    .or_else(|| {
                        root_tags
                            .iter()
                            .find(|tag| tag.name.rsplit(':').next() == Some("definitions"))
                    })
                    .and_then(|tag| tag.id.clone())
                    .ok_or_else(|| error("CMMN anchor has no linkable model boundary"))?;
                let suffix = expected_process_name.replace('.', "_");
                let definition_id = format!("Reconnect_{suffix}");
                let plan_id = format!("Plan_{definition_id}");
                if root_tags.iter().any(|tag| {
                    tag.id.as_deref() == Some(definition_id.as_str())
                        || tag.id.as_deref() == Some(plan_id.as_str())
                }) {
                    return Err(error(
                        "reconnect identities collide with existing model elements",
                    ));
                }
                let definition = opening(
                    "cmmn:processTask",
                    &[
                        attr("xmlns:cmmn", "http://www.omg.org/spec/CMMN/20151109/MODEL"),
                        attr("xmlns:ssw", "https://software-schematic.dev/schema/cmmn"),
                        attr("id", &definition_id),
                        attr("name", &expected_process_name),
                        attr("ssw:architecturalName", &expected_process_name),
                    ],
                    true,
                )?;
                let plan = opening(
                    "cmmn:planItem",
                    &[
                        attr("xmlns:cmmn", "http://www.omg.org/spec/CMMN/20151109/MODEL"),
                        attr("id", &plan_id),
                        attr("definitionRef", &definition_id),
                    ],
                    true,
                )?;
                *root_xml = add_child(root_xml, &parent, &(plan + &definition))?;
                guarded_documents.insert(diagram_path.clone(), target_xml);
                details.push(format!(
                    "Reconnect the existing {expected_process_name} diagram without replacing it"
                ));
            }
            DesignChange::RemoveNode { .. } => {
                let xml = documents.get_mut(&n.diagram).unwrap();
                *xml = remove_element(xml, &n.source_id)?;
                details.push("Retire this step and remove its direct flow connections".into());
            }
            DesignChange::UpdateNode {
                label, markdown, ..
            } => {
                let xml = documents.get_mut(&n.diagram).unwrap();
                if let Some(label) = label {
                    *xml = set_attributes(xml, &n.source_id, &[("name", &label)])?;
                    details.push(format!("Rename to {label}"));
                }
                if let Some(markdown) = markdown {
                    documents.insert(documentation_path(n), markdown);
                    if details.is_empty() {
                        for line in documents[&documentation_path(n)]
                            .lines()
                            .filter(|line| !line.trim().is_empty() && !line.trim().starts_with('#'))
                            .take(3)
                        {
                            details
                                .push(line.trim().trim_start_matches(['-', '*', ' ']).to_string());
                        }
                    }
                }
                let xml = documents.get_mut(&n.diagram).unwrap();
                *xml = set_attributes(
                    xml,
                    &n.source_id,
                    &[(
                        "xmlns:sswLive",
                        if n.diagram.ends_with(".cmmn") {
                            "https://software-schematic.dev/schema/cmmn"
                        } else {
                            "https://software-schematic.dev/schema/bpmn"
                        },
                    )],
                )?;
                *xml = set_attributes(
                    xml,
                    &n.source_id,
                    &[("sswLive:implementationStatus", "open")],
                )?;
            }
            DesignChange::SetNodeStatus { open, .. } => {
                let xml = documents.get_mut(&n.diagram).unwrap();
                *xml = set_attributes(
                    xml,
                    &n.source_id,
                    &[(
                        "xmlns:sswLive",
                        if n.diagram.ends_with(".cmmn") {
                            "https://software-schematic.dev/schema/cmmn"
                        } else {
                            "https://software-schematic.dev/schema/bpmn"
                        },
                    )],
                )?;
                *xml = set_attributes(
                    xml,
                    &n.source_id,
                    &[(
                        "sswLive:implementationStatus",
                        if open { "open" } else { "closed" },
                    )],
                )?;
                details.push(if open {
                    "Evaluate the current design for implementation".into()
                } else {
                    "Close until its design is updated".into()
                });
            }
            DesignChange::AddBpmnPool {
                pool_id,
                label,
                x,
                y,
                width,
                height,
                ..
            } => {
                valid_id(&pool_id)?;
                if !n.diagram.ends_with(".bpmn")
                    || [x, y, width, height].iter().any(|v| !v.is_finite())
                    || width <= 0.
                    || height <= 0.
                {
                    return Err(error(
                        "a system pool needs a BPMN diagram and finite positive dimensions",
                    ));
                }
                let xml = documents.get_mut(&n.diagram).unwrap();
                let list = tags(xml)?;
                if list.iter().any(|t| t.id.as_deref() == Some(&pool_id)) {
                    return Err(error("pool ID already exists"));
                }
                let root = list
                    .iter()
                    .find(|t| t.name.rsplit(':').next() == Some("definitions"))
                    .and_then(|t| t.id.clone())
                    .ok_or_else(|| error("BPMN definitions missing"))?;
                let existing_collaboration = list
                    .iter()
                    .find(|t| t.name.rsplit(':').next() == Some("collaboration"))
                    .and_then(|t| t.id.clone());
                let collaboration = existing_collaboration
                    .clone()
                    .unwrap_or_else(|| format!("Collaboration_{pool_id}"));
                let process = format!("Process_{pool_id}");
                if list.iter().any(|t| t.id.as_deref() == Some(&process)) {
                    return Err(error("system process identity already exists"));
                }
                let new_process = opening(
                    "bpmn:process",
                    &[
                        attr("xmlns:bpmn", "http://www.omg.org/spec/BPMN/20100524/MODEL"),
                        attr("id", &process),
                        attr("name", &label),
                    ],
                    true,
                )?;
                *xml = add_child(xml, &root, &new_process)?;
                if existing_collaboration.is_none() {
                    let mut children = String::new();
                    for t in list
                        .iter()
                        .filter(|t| t.name.rsplit(':').next() == Some("process"))
                    {
                        if let Some(id) = &t.id {
                            children += &opening(
                                "bpmn:participant",
                                &[
                                    attr("id", &format!("Pool_{id}")),
                                    attr("name", attribute(t, "name").unwrap_or(&n.label)),
                                    attr("processRef", id),
                                ],
                                true,
                            )?;
                            details.push(format!(
                                "Keep the existing {} flow in its own system pool",
                                attribute(t, "name").unwrap_or(&n.label)
                            ));
                        }
                    }
                    let collab = opening(
                        "bpmn:collaboration",
                        &[
                            attr("xmlns:bpmn", "http://www.omg.org/spec/BPMN/20100524/MODEL"),
                            attr("id", &collaboration),
                        ],
                        false,
                    )? + &children
                        + "</bpmn:collaboration>";
                    *xml = add_child(xml, &root, &collab)?;
                }
                let participant = opening(
                    "bpmn:participant",
                    &[
                        attr("xmlns:bpmn", "http://www.omg.org/spec/BPMN/20100524/MODEL"),
                        attr("id", &pool_id),
                        attr("name", &label),
                        attr("processRef", &process),
                    ],
                    true,
                )?;
                *xml = add_child(xml, &collaboration, &participant)?;
                let plane = tags(xml)?
                    .into_iter()
                    .find(|t| t.name.ends_with("BPMNPlane"))
                    .and_then(|t| t.id)
                    .ok_or_else(|| error("BPMN plane missing"))?;
                *xml = set_attributes(xml, &plane, &[("bpmnElement", &collaboration)])?;
                let shape = |id: &str, px: f64, py: f64, w: f64, h: f64| -> Result<String> {
                    Ok(opening(
                        "bpmndi:BPMNShape",
                        &[
                            attr("xmlns:bpmndi", "http://www.omg.org/spec/BPMN/20100524/DI"),
                            attr("id", &format!("LiveShape_{id}")),
                            attr("bpmnElement", id),
                            attr("isHorizontal", "true"),
                        ],
                        false,
                    )? + &opening(
                        "dc:Bounds",
                        &[
                            attr("xmlns:dc", "http://www.omg.org/spec/DD/20100524/DC"),
                            attr("x", &px.to_string()),
                            attr("y", &py.to_string()),
                            attr("width", &w.to_string()),
                            attr("height", &h.to_string()),
                        ],
                        true,
                    )? + "</bpmndi:BPMNShape>")
                };
                if existing_collaboration.is_none() {
                    for t in list
                        .iter()
                        .filter(|t| t.name.rsplit(':').next() == Some("process"))
                    {
                        if let Some(id) = &t.id {
                            *xml = add_child(
                                xml,
                                &plane,
                                &shape(&format!("Pool_{id}"), 0., 0., 800., 400.)?,
                            )?;
                        }
                    }
                }
                *xml = add_child(xml, &plane, &shape(&pool_id, x, y, width, height)?)?;
                details.push("Represent this system as a separate pool".into());
            }
            DesignChange::AddBpmnTask {
                node_id,
                label,
                markdown,
                x,
                y,
                ..
            } => {
                valid_id(&node_id)?;
                if !x.is_finite() || !y.is_finite() {
                    return Err(error("task coordinates must be finite"));
                }
                if !n.diagram.ends_with(".bpmn") {
                    return Err(error("addBpmnTask requires a BPMN parent"));
                }
                let xml = documents.get_mut(&n.diagram).unwrap();
                let list = tags(xml)?;
                if list.iter().any(|t| t.id.as_deref() == Some(&node_id)) {
                    return Err(error("node ID already exists"));
                }
                let parent = process_id(xml, &n.source_id)?;
                let child = opening(
                    &element_type,
                    &[
                        attr("xmlns:bpmn", "http://www.omg.org/spec/BPMN/20100524/MODEL"),
                        attr(
                            "xmlns:sswLive",
                            "https://software-schematic.dev/schema/bpmn",
                        ),
                        attr("id", &node_id),
                        attr("name", &label),
                        attr("sswLive:implementationStatus", "open"),
                    ],
                    true,
                )?;
                let child = if definitions.is_empty() {
                    child
                } else {
                    let mut body = child.trim_end_matches("/>").to_string() + ">";
                    for definition in &definitions {
                        let local = definition.trim_start_matches("bpmn:");
                        let tag =
                            format!("bpmn:{}{}", local[..1].to_ascii_lowercase(), &local[1..]);
                        body += &opening(&tag, &[], true)?;
                    }
                    body + &format!("</{element_type}>")
                };
                *xml = add_child(xml, &parent, &child)?;
                let plane = tags(xml)?
                    .into_iter()
                    .find(|t| t.name.rsplit(':').next() == Some("BPMNPlane"))
                    .and_then(|t| t.id)
                    .ok_or_else(|| error("BPMN plane missing"))?;
                let (width, height) = if element_type.ends_with("Event") {
                    (36, 36)
                } else if element_type.ends_with("Gateway") {
                    (50, 50)
                } else {
                    (100, 80)
                };
                let bounds = opening(
                    "dc:Bounds",
                    &[
                        attr("xmlns:dc", "http://www.omg.org/spec/DD/20100524/DC"),
                        attr("x", &x.to_string()),
                        attr("y", &y.to_string()),
                        attr("width", &width.to_string()),
                        attr("height", &height.to_string()),
                    ],
                    true,
                )?;
                let shape = opening(
                    "bpmndi:BPMNShape",
                    &[
                        attr("xmlns:bpmndi", "http://www.omg.org/spec/BPMN/20100524/DI"),
                        attr("id", &format!("LiveShape_{node_id}")),
                        attr("bpmnElement", &node_id),
                    ],
                    false,
                )? + &bounds
                    + "</bpmndi:BPMNShape>";
                *xml = add_child(xml, &plane, &shape)?;
                let mut created = n.clone();
                created.source_id = node_id;
                documents.insert(documentation_path(&created), markdown);
                details.push(format!("Add this step to {}", n.label));
            }
            DesignChange::ConnectBpmn {
                source_ref,
                target_ref,
                flow_id,
                label,
                ..
            } => {
                valid_id(&flow_id)?;
                // Exact local IDs allow connections to nodes created earlier in this batch.
                let endpoint = |reference: &str| -> Result<NodeInput> {
                    if let Ok(existing) = node(&state, reference) {
                        return Ok(existing.clone());
                    }
                    valid_id(reference)?;
                    let xml = documents.get(&n.diagram).unwrap();
                    let list = tags(xml)?;
                    let tag = find(&list, reference)?;
                    let mut input = n.clone();
                    input.source_id = reference.into();
                    input.label = tag
                        .attrs
                        .iter()
                        .find(|(key, _)| key == "name")
                        .map(|(_, value)| value.clone())
                        .unwrap_or_else(|| reference.into());
                    Ok(input)
                };
                let source = endpoint(&source_ref)?;
                let target = endpoint(&target_ref)?;
                if source.diagram != n.diagram
                    || target.diagram != n.diagram
                    || !n.diagram.ends_with(".bpmn")
                {
                    return Err(error(
                        "sequence flow endpoints must be in the same BPMN diagram",
                    ));
                }
                let xml = documents.get_mut(&n.diagram).unwrap();
                let parent = if edge_type == "bpmn:messageFlow" {
                    let source_pool = message_pool(xml, &source.source_id)?;
                    let target_pool = message_pool(xml, &target.source_id)?;
                    if source_pool == target_pool {
                        return Err(error("message edges require different pools"));
                    }
                    let list = tags(xml)?;
                    let source_tag = find(&list, &source_pool)?;
                    let target_tag = find(&list, &target_pool)?;
                    list.iter()
                        .find(|t| {
                            t.name.rsplit(':').next() == Some("collaboration")
                                && t.start < source_tag.start
                                && t.end > source_tag.end
                                && t.start < target_tag.start
                                && t.end > target_tag.end
                        })
                        .and_then(|t| t.id.clone())
                        .ok_or_else(|| error("message edge pools must share a collaboration"))?
                } else {
                    let source_process = sequence_process(xml, &source.source_id)?;
                    let target_process = sequence_process(xml, &target.source_id)?;
                    if source_process != target_process {
                        return Err(error("sequence edges cannot cross pools"));
                    }
                    source_process
                };
                if tags(xml)?.iter().any(|t| t.id.as_deref() == Some(&flow_id)) {
                    return Err(error("flow ID already exists"));
                }
                let flow = opening(
                    &edge_type,
                    &[
                        attr("xmlns:bpmn", "http://www.omg.org/spec/BPMN/20100524/MODEL"),
                        attr("id", &flow_id),
                        attr("name", &label),
                        attr("sourceRef", &source.source_id),
                        attr("targetRef", &target.source_id),
                    ],
                    true,
                )?;
                *xml = add_child(xml, &parent, &flow)?;
                let (sx, sy, sw, sh) = bounds(xml, &source.source_id)?;
                let (tx, ty, _, th) = bounds(xml, &target.source_id)?;
                let plane = tags(xml)?
                    .into_iter()
                    .find(|t| t.name.ends_with("BPMNPlane"))
                    .and_then(|t| t.id)
                    .ok_or_else(|| error("BPMN plane missing"))?;
                let edge = opening(
                    "bpmndi:BPMNEdge",
                    &[
                        attr("xmlns:bpmndi", "http://www.omg.org/spec/BPMN/20100524/DI"),
                        attr("xmlns:di", "http://www.omg.org/spec/DD/20100524/DI"),
                        attr("id", &format!("LiveEdge_{flow_id}")),
                        attr("bpmnElement", &flow_id),
                    ],
                    false,
                )? + &opening(
                    "di:waypoint",
                    &[
                        attr("x", &(sx + sw).to_string()),
                        attr("y", &(sy + sh / 2.).to_string()),
                    ],
                    true,
                )? + &opening(
                    "di:waypoint",
                    &[
                        attr("x", &tx.to_string()),
                        attr("y", &(ty + th / 2.).to_string()),
                    ],
                    true,
                )? + "</bpmndi:BPMNEdge>";
                *xml = add_child(xml, &plane, &edge)?;
                details.push(format!(
                    "Continue from {} to {}{}",
                    source.label,
                    target.label,
                    if label.is_empty() {
                        String::new()
                    } else {
                        format!(" when {label}")
                    }
                ));
            }
        }
        if details.is_empty() {
            details.push("Keep the current behavior and evaluate this design update".into());
        }
        if let Some(outline) = summaries.iter_mut().find(|s| s.node_name == node_name) {
            outline.scope_changes.extend(details);
        } else {
            summaries.push(DesignOutline {
                node_name,
                scope_changes: details,
            });
        }
    }
    // Layout is part of the structural transaction, in preview as well as apply.
    // Batch related additions/connections before invoking the engine once per diagram.
    // A failure here leaves every diagram, CMMN anchor and Markdown file untouched.
    for path in structural_diagrams {
        let input = documents[&path].clone();
        let laid_out = tokio::task::spawn_blocking(move || layout::reflow(&input))
            .await
            .map_err(|e| error(&format!("BPMN layout worker failed: {e}")))??;
        documents.insert(path, laid_out);
    }
    if !request.apply {
        let mut revisions = vec![];
        for path in documents.keys().chain(guarded_documents.keys()) {
            let file = runtime.app.resolve(path, true)?;
            let revision = if file.exists() {
                let text = std::fs::read_to_string(file)?;
                let body = if path.ends_with(".md") {
                    crate::embedding_document::parse_markdown(&text).body
                } else {
                    text
                };
                crate::content_revision(body.as_bytes())
            } else {
                crate::delivery_protocol::MISSING_REVISION.into()
            };
            revisions.push(crate::delivery_protocol::DocumentRevision {
                path: path.clone(),
                revision,
            });
        }
        return Ok(DesignResult {
            applied: false,
            live_model_verified: false,
            changes: summaries,
            documents: revisions,
        });
    }
    for (path, content) in &guarded_documents {
        let expected = request
            .expected_revisions
            .get(path)
            .ok_or_else(|| error(&format!("expected revision required for {path}")))?;
        let current = crate::content_revision(content.as_bytes());
        if expected != &current {
            return Err(error(&format!("stale revision for {path}")));
        }
        let on_disk = std::fs::read_to_string(runtime.app.resolve(path, false)?)?;
        if crate::content_revision(on_disk.as_bytes()) != current {
            return Err(error(&format!("stale revision for {path}")));
        }
    }
    for (path, xml) in documents
        .iter_mut()
        .filter(|(path, _)| path.ends_with(".bpmn") || path.ends_with(".cmmn"))
    {
        if layout_only {
            continue;
        }
        let root = tags(xml)?
            .into_iter()
            .find(|t| t.name.rsplit(':').next() == Some("definitions"))
            .and_then(|t| t.id);
        if let Some(root) = root {
            *xml = set_attributes(
                xml,
                &root,
                &[(
                    "xmlns:sswLifecycle",
                    if path.ends_with(".bpmn") {
                        "https://software-schematic.dev/schema/bpmn"
                    } else {
                        "https://software-schematic.dev/schema/cmmn"
                    },
                )],
            )?;
            *xml = set_attributes(xml, &root, &[("sswLifecycle:lifecycleVersion", "live-1")])?;
        }
    }
    let writes = documents
        .into_iter()
        .map(|(path, content)| {
            let expected = request
                .expected_revisions
                .get(&path)
                .cloned()
                .ok_or_else(|| error(&format!("expected revision required for {path}")))?;
            Ok(crate::CoordinatedWrite {
                path,
                content,
                expected_revision: expected,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let written = crate::coordinated_write_documents(&runtime.app, writes, None).await?;
    for document in &written {
        runtime
            .graph
            .notify_document_changed(
                &document.path,
                crate::schematic_mcp::DocumentChangeKind::Replaced,
            )
            .await;
    }
    runtime.graph.verify_live_documents(&written).await?;
    for path in guarded_documents.keys() {
        let (nodes, _) = runtime.graph.live_inventory().await;
        if !nodes.iter().any(|node| &node.diagram == path) {
            return Err(error(&format!(
                "reconnected diagram is still unreachable: {path}"
            )));
        }
    }
    for scope_ref in affected_scopes {
        // Refreshing an already-bound overview must not claim its descendants
        // away from controllers that subsequently selected narrower scopes.
        if state
            .scope_owners
            .get(&scope_ref)
            .is_some_and(|(_, owner)| owner == &controller.id)
        {
            continue;
        }
        runtime
            .live_command(crate::live_sessions::Command::Start {
                chat_id: controller.chat_id.clone(),
                name: controller.name.clone(),
                scope_ref,
            })
            .await?;
    }
    Ok(DesignResult {
        applied: true,
        live_model_verified: true,
        changes: summaries,
        documents: written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematic_graph::LoadOptions;
    #[tokio::test]
    async fn first_design_publication_binds_preexisting_goals_without_build_request() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
        std::fs::create_dir_all(dir.path().join("schematics")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "goal-first").unwrap();
        std::fs::write(dir.path().join("schematics/main.cmmn"), r#"<cmmn:definitions xmlns:cmmn="http://www.omg.org/spec/CMMN/20151109/MODEL" xmlns:ssw="https://software-schematic.dev/schema/cmmn" id="Root" ssw:packageName="shop" ssw:lifecycleVersion="live-1"><cmmn:case id="Case"><cmmn:casePlanModel id="Model" name="Feature goals"/></cmmn:case></cmmn:definitions>"#).unwrap();
        let runtime = crate::project_runtime::ProjectRuntime::load(
            dir.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        runtime
            .graph
            .attach_workflow(std::sync::Arc::new(runtime.clone()))
            .await;
        let opened = runtime
            .live_command(crate::live_sessions::Command::Open {
                chat_id: "early".into(),
                name: "Future feature".into(),
                goal: "Implement the configured-value operation".into(),
            })
            .await
            .unwrap();
        let session_id = opened["sessionId"].as_str().unwrap().to_string();
        runtime
            .live_command(crate::live_sessions::Command::AddGoal {
                session_id: session_id.clone(),
                goal: "Execute the documented core scenario".into(),
            })
            .await
            .unwrap();
        let before = runtime.live_state().await.unwrap();
        assert!(before.sessions[&session_id].tasks.is_empty());
        assert!(before.sessions[&session_id].execution_request > 0);
        let anchor = before
            .nodes
            .values()
            .find(|n| n.input.source_id == "Model")
            .unwrap()
            .input
            .id
            .clone();
        let changes = vec![DesignChange::CreateBpmnProcess {
            anchor_ref: anchor,
            qualified_name: "shop.ReadValue".into(),
            system_name: "Configured value service".into(),
            configuration: "Read-only service with a configured return value.".into(),
            steps: vec![
                NewStep { name: "Request value".into(), markdown: "Trigger one configured-value read.".into(), kind: "startEvent".into() },
                NewStep { name: "Return configured value".into(), markdown: "Return the configured value unchanged; acceptance compares exact returned value.".into(), kind: "serviceTask".into() },
                NewStep { name: "Value returned".into(), markdown: "The request completed with the configured value.".into(), kind: "endEvent".into() },
            ],
            flows: vec![NewFlow { from: 0, to: 1, condition: "".into() }, NewFlow { from: 1, to: 2, condition: "".into() }, NewFlow { from: 1, to: 1, condition: "retry".into() }],
        }];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: changes.clone(),
            },
        )
        .await
        .unwrap();
        assert!(
            runtime.live_state().await.unwrap().sessions[&session_id]
                .tasks
                .is_empty()
        );
        let root_before = std::fs::read_to_string(dir.path().join("schematics/main.cmmn")).unwrap();
        let mut invalid = changes.clone();
        if let DesignChange::CreateBpmnProcess { flows, .. } = &mut invalid[0] {
            flows.push(NewFlow {
                from: 99,
                to: 0,
                condition: "invalid endpoint".into(),
            });
        }
        let failure = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .iter()
                    .map(|d| (d.path.clone(), d.revision.clone()))
                    .collect(),
                changes: invalid,
            },
        )
        .await
        .unwrap_err();
        assert!(failure.to_string().contains("missing named step"));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("schematics/main.cmmn")).unwrap(),
            root_before
        );
        assert!(
            !dir.path()
                .join("schematics/shop/ReadValue/main.bpmn")
                .exists()
        );
        assert!(
            !dir.path()
                .join("schematics/shop/ReadValue/docs/Step_1.md")
                .exists()
        );
        let result = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|d| (d.path, d.revision))
                    .collect(),
                changes,
            },
        )
        .await
        .unwrap();
        assert!(result.applied && result.live_model_verified);
        let published = runtime.live_state().await.unwrap();
        let current = &published.sessions[&session_id];
        assert_eq!(current.goals.len(), 2);
        assert_eq!(
            current.execution_request,
            before.sessions[&session_id].execution_request
        );
        assert!(!current.paused);
        assert!(
            current
                .tasks
                .values()
                .any(|t| t.purpose == "evaluate" && t.label == "Return configured value")
        );
        let xml = std::fs::read_to_string(dir.path().join("schematics/shop/ReadValue/main.bpmn"))
            .unwrap();
        assert_eq!(
            (
                bounds(&xml, "Step_0").unwrap().2,
                bounds(&xml, "Step_0").unwrap().3
            ),
            (36., 36.)
        );
        assert_eq!(
            (
                bounds(&xml, "Step_2").unwrap().2,
                bounds(&xml, "Step_2").unwrap().3
            ),
            (36., 36.)
        );
        assert!(bounds(&xml, "Step_0").unwrap().0 < bounds(&xml, "Step_1").unwrap().0);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("schematics/shop/ReadValue/docs/Step_1.md"))
                .unwrap(),
            "Return the configured value unchanged; acceptance compares exact returned value."
        );
    }

    #[tokio::test]
    async fn reconnects_an_existing_orphan_without_rewriting_its_identity_or_history() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
        std::fs::create_dir_all(dir.path().join("schematics/acme/Orphan/docs")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "reconnect").unwrap();
        std::fs::write(dir.path().join("schematics/main.cmmn"), r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="acme"><cmmn:casePlanModel id="Model"/></cmmn:definitions>"#).unwrap();
        let orphan = r#"<bpmn:definitions xmlns:bpmn="x" xmlns:ssw="y" id="OrphanDefs" ssw:processName="acme.Orphan"><bpmn:process id="OriginalProcess"><bpmn:task id="OriginalTask" name="Keep me"/></bpmn:process></bpmn:definitions>"#;
        std::fs::write(dir.path().join("schematics/acme/Orphan/main.bpmn"), orphan).unwrap();
        std::fs::write(
            dir.path()
                .join("schematics/acme/Orphan/docs/OriginalTask.md"),
            "attached history marker",
        )
        .unwrap();
        let runtime = crate::project_runtime::ProjectRuntime::load(
            dir.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        runtime
            .graph
            .attach_workflow(std::sync::Arc::new(runtime.clone()))
            .await;
        let state = runtime.live_state().await.unwrap();
        let anchor = state
            .nodes
            .values()
            .find(|node| node.input.diagram == "main.cmmn")
            .unwrap()
            .input
            .id
            .clone();
        let session = runtime
            .live_command(crate::live_sessions::Command::Open {
                chat_id: "chat".into(),
                name: "Reconnect".into(),
                goal: "Reconnect orphan".into(),
            })
            .await
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        let wrong = DesignChange::ReconnectBpmnProcess {
            anchor_ref: anchor.clone(),
            diagram_path: "acme/Orphan/main.bpmn".into(),
            expected_process_name: "acme.Wrong".into(),
        };
        assert!(
            edit(
                &runtime,
                DesignRequest {
                    session_id: session.clone(),
                    scope_changes: BTreeMap::new(),
                    apply: false,
                    expected_revisions: BTreeMap::new(),
                    changes: vec![wrong]
                }
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("does not match")
        );
        let cyclic = orphan.replace("<bpmn:process id=", "<bpmn:callActivity id=\"Cycle\" ssw:architecturalName=\"acme.Orphan\"/><bpmn:process id=");
        std::fs::write(dir.path().join("schematics/acme/Orphan/main.bpmn"), cyclic).unwrap();
        let cycle = DesignChange::ReconnectBpmnProcess {
            anchor_ref: anchor.clone(),
            diagram_path: "acme/Orphan/main.bpmn".into(),
            expected_process_name: "acme.Orphan".into(),
        };
        assert!(
            edit(
                &runtime,
                DesignRequest {
                    session_id: session.clone(),
                    scope_changes: BTreeMap::new(),
                    apply: false,
                    expected_revisions: BTreeMap::new(),
                    changes: vec![cycle]
                }
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("cycle")
        );
        std::fs::write(dir.path().join("schematics/acme/Orphan/main.bpmn"), orphan).unwrap();
        let change = DesignChange::ReconnectBpmnProcess {
            anchor_ref: anchor,
            diagram_path: "acme/Orphan/main.bpmn".into(),
            expected_process_name: "acme.Orphan".into(),
        };
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: vec![change.clone()],
            },
        )
        .await
        .unwrap();
        assert!(
            preview
                .documents
                .iter()
                .any(|document| document.path == "acme/Orphan/main.bpmn")
        );
        let mut revisions: BTreeMap<_, _> = preview
            .documents
            .into_iter()
            .map(|document| (document.path, document.revision))
            .collect();
        revisions.insert("acme/Orphan/main.bpmn".into(), "stale".into());
        assert!(
            edit(
                &runtime,
                DesignRequest {
                    session_id: session.clone(),
                    scope_changes: BTreeMap::new(),
                    apply: true,
                    expected_revisions: revisions,
                    changes: vec![change.clone()]
                }
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("stale revision")
        );
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: vec![change.clone()],
            },
        )
        .await
        .unwrap();
        let applied = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|document| (document.path, document.revision))
                    .collect(),
                changes: vec![change.clone()],
            },
        )
        .await
        .unwrap();
        assert!(applied.applied && applied.live_model_verified);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("schematics/acme/Orphan/main.bpmn")).unwrap(),
            orphan
        );
        assert_eq!(
            std::fs::read_to_string(
                dir.path()
                    .join("schematics/acme/Orphan/docs/OriginalTask.md")
            )
            .unwrap(),
            "attached history marker"
        );
        let published = runtime.live_state().await.unwrap();
        assert!(
            published
                .nodes
                .values()
                .any(|node| node.input.source_id == "OriginalTask")
        );
        assert!(
            edit(
                &runtime,
                DesignRequest {
                    session_id: session,
                    scope_changes: BTreeMap::new(),
                    apply: false,
                    expected_revisions: BTreeMap::new(),
                    changes: vec![change]
                }
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("already connected")
        );
    }
    #[tokio::test]
    async fn overview_updates_roundtrip_through_main_markdown_and_preserve_children() {
        for kind in ["bpmn", "cmmn"] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
            std::fs::create_dir_all(dir.path().join("schematics/docs")).unwrap();
            std::fs::write(dir.path().join(".ss/project-id"), "overview-write").unwrap();
            let xml = if kind == "cmmn" {
                r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:task id="Child" name="Child"/></cmmn:definitions>"#
            } else {
                // The root remains CMMN; the flow is linked through a process task.
                std::fs::write(dir.path().join("schematics/main.cmmn"), r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:processTask id="Link" ssw:architecturalName="shop.Order"/></cmmn:definitions>"#).unwrap();
                std::fs::create_dir_all(dir.path().join("schematics/shop/Order/docs")).unwrap();
                r#"<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:ssw="y" id="Flow" ssw:processName="shop.Order"><bpmn:process id="Process"><bpmn:task id="Child" name="Child"/></bpmn:process></bpmn:definitions>"#
            };
            let folder = if kind == "cmmn" {
                "schematics"
            } else {
                "schematics/shop/Order"
            };
            std::fs::write(dir.path().join(folder).join(format!("main.{kind}")), xml).unwrap();
            let overview = dir.path().join(folder).join("main.md");
            let child = dir.path().join(folder).join("docs/Child.md");
            std::fs::write(&overview, "Original overview.").unwrap();
            std::fs::write(&child, "Preserve child acceptance details.").unwrap();
            let runtime = crate::project_runtime::ProjectRuntime::load(
                dir.path(),
                LoadOptions::deterministic_test(),
            )
            .unwrap();
            runtime
                .graph
                .attach_workflow(std::sync::Arc::new(runtime.clone()))
                .await;
            let state = runtime.live_state().await.unwrap();
            let target = state
                .nodes
                .values()
                .find(|n| n.input.element_type == kind)
                .unwrap()
                .input
                .clone();
            assert_eq!(target.markdown, "Original overview.");
            let opened = runtime
                .live_command(crate::live_sessions::Command::Open {
                    chat_id: "overview-controller".into(),
                    name: "Overview".into(),
                    goal: "Publish overview rule".into(),
                })
                .await
                .unwrap();
            let mut request = DesignRequest {
                session_id: opened["sessionId"].as_str().unwrap().into(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: vec![DesignChange::UpdateNode {
                    node_ref: target.id.clone(),
                    label: None,
                    markdown: Some("Require the published overview rule.".into()),
                }],
            };
            runtime
                .live_command(crate::live_sessions::Command::Start {
                    chat_id: "overview-controller".into(),
                    name: "Overview".into(),
                    scope_ref: target.id.clone(),
                })
                .await
                .unwrap();
            let child_ref = state
                .nodes
                .values()
                .find(|n| n.input.diagram == target.diagram && n.input.source_id == "Child")
                .unwrap()
                .input
                .id
                .clone();
            let child_session = runtime
                .live_command(crate::live_sessions::Command::Start {
                    chat_id: "child-controller".into(),
                    name: "Child work".into(),
                    scope_ref: child_ref.clone(),
                })
                .await
                .unwrap();
            let ownership = runtime.live_state().await.unwrap().scope_owners;
            let preview = edit(
                &runtime,
                DesignRequest {
                    session_id: request.session_id.clone(),
                    scope_changes: BTreeMap::new(),
                    apply: false,
                    expected_revisions: BTreeMap::new(),
                    changes: request.changes.clone(),
                },
            )
            .await
            .unwrap();
            let expected_path = format!(
                "{}/main.md",
                std::path::Path::new(&target.diagram)
                    .parent()
                    .unwrap()
                    .display()
            );
            let expected_path = expected_path.trim_start_matches('/');
            assert!(preview.documents.iter().any(|d| d.path == expected_path));
            assert_eq!(
                std::fs::read_to_string(&overview).unwrap(),
                "Original overview."
            );
            request.apply = true;
            request.expected_revisions = preview
                .documents
                .into_iter()
                .map(|d| (d.path, d.revision))
                .collect();
            let result = edit(&runtime, request).await.unwrap();
            assert!(result.applied && result.live_model_verified);
            let published = runtime.live_state().await.unwrap();
            assert_eq!(published.scope_owners, ownership);
            assert_eq!(
                published.node_owners[&child_ref],
                child_session["sessionId"].as_str().unwrap()
            );
            assert_eq!(
                published.nodes[&target.id].input.markdown,
                "Require the published overview rule."
            );
            assert_eq!(
                std::fs::read_to_string(&overview).unwrap(),
                "Require the published overview rule."
            );
            assert_eq!(
                std::fs::read_to_string(&child).unwrap(),
                "Preserve child acceptance details."
            );
            assert!(
                !dir.path()
                    .join(folder)
                    .join(format!("docs/{}.md", target.source_id))
                    .exists()
            );
        }
    }

    #[tokio::test]
    async fn chat_preview_and_apply_work_without_a_browser_and_reopen_nodes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
        std::fs::create_dir_all(dir.path().join("schematics/shop/Order")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "headless").unwrap();
        std::fs::write(dir.path().join("schematics/main.cmmn"),r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:processTask id="OrderDefinition" ssw:architecturalName="shop.Order"/><cmmn:planItem id="Order" definitionRef="OrderDefinition"/></cmmn:definitions>"#).unwrap();
        std::fs::write(dir.path().join("schematics/shop/Order/main.bpmn"),r#"<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:ssw="https://software-schematic.dev/schema/bpmn" id="Defs" ssw:processName="shop.Order" ssw:lifecycleVersion="live-1"><bpmn:process id="Process"><bpmn:task id="A" name="Read value" ssw:implementationStatus="closed"/></bpmn:process><bpmndi:BPMNDiagram id="Diagram"><bpmndi:BPMNPlane id="Plane" bpmnElement="Process"><bpmndi:BPMNShape id="Shape" bpmnElement="A"><dc:Bounds x="100" y="100" width="100" height="80"/></bpmndi:BPMNShape></bpmndi:BPMNPlane></bpmndi:BPMNDiagram></bpmn:definitions>"#).unwrap();
        let runtime = crate::project_runtime::ProjectRuntime::load(
            dir.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        runtime
            .graph
            .attach_workflow(std::sync::Arc::new(runtime.clone()))
            .await;
        let state = runtime.live_state().await.unwrap();
        let node = state
            .nodes
            .values()
            .find(|n| n.input.source_id == "A")
            .unwrap();
        let node_ref = node.input.id.clone();
        let opened = runtime
            .live_command(crate::live_sessions::Command::Open {
                chat_id: "controller".into(),
                name: "Configured value".into(),
                goal: "Read the configured value".into(),
            })
            .await
            .unwrap();
        let session_id = opened["sessionId"].as_str().unwrap().to_string();
        let changes = vec![DesignChange::UpdateNode {
            node_ref: node_ref.clone(),
            label: Some("Read configured value".into()),
            markdown: Some("Return the configured value.".into()),
        }];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: changes.clone(),
            },
        )
        .await
        .unwrap();
        assert!(!preview.applied);
        assert_eq!(preview.changes.len(), 1);
        assert_eq!(preview.changes[0].node_name, "Read value");
        assert!(
            preview.changes[0]
                .scope_changes
                .iter()
                .any(|s| s.contains("configured value"))
        );
        assert!(!dir.path().join("schematics/shop/Order/docs/A.md").exists());
        let revisions = preview
            .documents
            .into_iter()
            .map(|d| (d.path, d.revision))
            .collect();
        let result = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: revisions,
                changes,
            },
        )
        .await
        .unwrap();
        assert!(result.applied);
        assert!(result.live_model_verified);
        let published = runtime.live_state().await.unwrap();
        let current = &published.nodes[&node_ref].input;
        assert_eq!(current.label, "Read configured value");
        assert_eq!(current.markdown, "Return the configured value.");
        let xml =
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/main.bpmn")).unwrap();
        assert!(xml.contains("Read configured value"));
        assert!(xml.contains("implementationStatus=\"open\""));
        assert_eq!(
            bounds(&xml, "A").unwrap(),
            (100., 100., 100., 80.),
            "Markdown and label updates must not reflow"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/docs/A.md")).unwrap(),
            "Return the configured value."
        );
        let before =
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/main.bpmn")).unwrap();
        let image = render_saved(&runtime, "shop/Order/main.bpmn").unwrap();
        assert!(image.svg.contains("Read configured value"));
        assert!(image.svg.contains("#62c88a"));
        assert!(std::path::Path::new(&image.artifact_path).exists());
        assert_eq!(
            before,
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/main.bpmn")).unwrap()
        );
        let root = runtime
            .live_state()
            .await
            .unwrap()
            .nodes
            .values()
            .find(|n| n.input.diagram == "main.cmmn")
            .unwrap()
            .input
            .id
            .clone();
        assert!(
            render(&runtime, FlowImageRequest { node_ref: root })
                .await
                .unwrap_err()
                .to_string()
                .contains("implementation continues")
        );
        // Current tool schemas must be valid even without a browser/GUI application.
        let schema = schemars::schema_for!(crate::schematic_mcp::LiveCommandRequest);
        assert_eq!(schema.get("type").and_then(|v| v.as_str()), Some("object"));
        let additions = vec![
            DesignChange::AddBpmnElement {
                parent_ref: node_ref.clone(),
                node_id: "Done".into(),
                bpmn_type: "bpmn:EndEvent".into(),
                label: "Done".into(),
                markdown: "Complete the request.".into(),
                event_definitions: vec![],
                x: 400.,
                y: 100.,
            },
            DesignChange::ConnectBpmnEdge {
                parent_ref: node_ref.clone(),
                source_ref: node_ref.clone(),
                target_ref: "Done".into(),
                flow_id: "Finish".into(),
                label: "".into(),
                bpmn_type: "bpmn:SequenceFlow".into(),
            },
        ];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: additions.clone(),
            },
        )
        .await
        .unwrap();
        let result = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|d| (d.path, d.revision))
                    .collect(),
                changes: additions,
            },
        )
        .await
        .unwrap();
        assert!(result.live_model_verified);
        let (nodes, _) = runtime.graph.live_inventory().await;
        assert!(nodes.iter().any(|n| n.source_id == "Done"));
        let xml =
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/main.bpmn")).unwrap();
        assert!(xml.contains("bpmn:endEvent"));
        assert!(xml.contains("bpmnElement=\"Finish\""));
        let end = bounds(&xml, "Done").unwrap();
        assert_eq!((end.2, end.3), (36., 36.));
        assert_ne!(
            (end.0, end.1),
            (400., 100.),
            "structural edits must use engine geometry without a reset request"
        );
        assert_ne!(bounds(&xml, "A").unwrap(), (100., 100., 100., 80.));
        let done = nodes
            .iter()
            .find(|n| n.source_id == "Done")
            .unwrap()
            .id
            .clone();
        let removals = vec![DesignChange::RemoveNode { node_ref: done }];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: removals.clone(),
            },
        )
        .await
        .unwrap();
        let removed = edit(
            &runtime,
            DesignRequest {
                session_id: session_id.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|d| (d.path, d.revision))
                    .collect(),
                changes: removals,
            },
        )
        .await
        .unwrap();
        assert!(removed.applied && removed.live_model_verified);
        let remaining =
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/main.bpmn")).unwrap();
        assert!(!remaining.contains("id=\"Done\"") && !remaining.contains("id=\"Finish\""));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/docs/Done.md")).unwrap(),
            "Complete the request."
        );

        assert_eq!(
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/docs/A.md")).unwrap(),
            "Return the configured value."
        );
    }
    #[tokio::test]
    async fn new_chat_approved_flow_is_linked_and_evaluated_without_a_browser() {
        use crate::live_sessions::Command;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
        std::fs::create_dir_all(dir.path().join("schematics")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "new-flow").unwrap();
        std::fs::write(
            dir.path().join("schematics/main.cmmn"),
            include_str!("../assets/starter.cmmn"),
        )
        .unwrap();
        let runtime = crate::project_runtime::ProjectRuntime::load(
            dir.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        let session = runtime
            .live_command(Command::Open {
                chat_id: "controller".into(),
                name: "Storage".into(),
                goal: "Read and return a stored value".into(),
            })
            .await
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        let before = runtime.live_state().await.unwrap();
        let anchor = before
            .nodes
            .values()
            .find(|n| n.input.source_id == "Definitions_1")
            .unwrap()
            .input
            .id
            .clone();
        let changes = vec![DesignChange::CreateBpmnProcess {
            anchor_ref: anchor,
            qualified_name: "storage.ObjectStore".into(),
            system_name: "Object storage".into(),
            configuration: "Endpoint: http://object-store:9000".into(),
            steps: vec![
                NewStep {
                    name: "Read value".into(),
                    markdown: "Read the requested value.".into(),
                    kind: "serviceTask".into(),
                },
                NewStep {
                    name: "Return value".into(),
                    markdown: "Return the value to the caller.".into(),
                    kind: "task".into(),
                },
            ],
            flows: vec![NewFlow {
                from: 0,
                to: 1,
                condition: "".into(),
            }],
        }];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: changes.clone(),
            },
        )
        .await
        .unwrap();
        assert!(preview.changes.iter().any(|c| c.node_name == "Read value"));
        assert!(
            preview
                .changes
                .iter()
                .all(|c| !c.node_name.starts_with("Step_"))
        );
        edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|d| (d.path, d.revision))
                    .collect(),
                changes,
            },
        )
        .await
        .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let state = runtime.live_state().await.unwrap();
                if state.nodes.values().any(|n| n.input.label == "Read value") {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let state = runtime.live_state().await.unwrap();
        assert_eq!(
            state.sessions[&session].tasks.len(),
            2,
            "only authored steps need evaluation, not diagram containers or the entire design"
        );
        let pool = state
            .nodes
            .values()
            .find(|n| n.input.source_id == "System_1")
            .unwrap();
        assert_eq!(pool.input.markdown, "Endpoint: http://object-store:9000");
        let image = render_saved(&runtime, "storage/ObjectStore/main.bpmn").unwrap();
        assert!(image.svg.contains("Read value"));
        assert!(image.svg.contains("Return value"));
    }

    #[tokio::test]
    async fn layout_reset_is_revision_guarded_and_does_not_create_build_work() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
        std::fs::create_dir_all(dir.path().join("schematics/shop/Order/docs")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "layout").unwrap();
        std::fs::write(dir.path().join("schematics/main.cmmn"),r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:processTask id="OrderDefinition" ssw:architecturalName="shop.Order"/><cmmn:planItem id="Order" definitionRef="OrderDefinition"/></cmmn:definitions>"#).unwrap();
        let path = dir.path().join("schematics/shop/Order/main.bpmn");
        let original = layout::reflow_fixture();
        std::fs::write(&path, &original).unwrap();
        let markdown = dir.path().join("schematics/shop/Order/docs/Start.md");
        std::fs::write(&markdown, "Keep this contract.").unwrap();
        let runtime = crate::project_runtime::ProjectRuntime::load(
            dir.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        runtime
            .graph
            .attach_workflow(std::sync::Arc::new(runtime.clone()))
            .await;
        let before = runtime.live_state().await.unwrap();
        let target = before
            .nodes
            .values()
            .find(|n| n.input.source_id == "Start")
            .unwrap()
            .input
            .id
            .clone();
        let opened = runtime
            .live_command(crate::live_sessions::Command::Open {
                chat_id: "layout".into(),
                name: "Repair layout".into(),
                goal: "Restore standard layout".into(),
            })
            .await
            .unwrap();
        let session = opened["sessionId"].as_str().unwrap().to_string();
        let changes = vec![DesignChange::ResetBpmnLayout {
            diagram_ref: target,
            reflow: false,
        }];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: changes.clone(),
            },
        )
        .await
        .unwrap();
        assert!(!preview.applied);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        let mut revisions: BTreeMap<_, _> = preview
            .documents
            .into_iter()
            .map(|d| (d.path, d.revision))
            .collect();
        let correct = revisions.clone();
        for v in revisions.values_mut() {
            *v = "stale".into();
        }
        assert!(
            edit(
                &runtime,
                DesignRequest {
                    session_id: session.clone(),
                    scope_changes: BTreeMap::new(),
                    apply: true,
                    expected_revisions: revisions,
                    changes: changes.clone()
                }
            )
            .await
            .is_err()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        let applied = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: correct,
                changes,
            },
        )
        .await
        .unwrap();
        assert!(applied.applied && applied.live_model_verified);
        assert_eq!(
            std::fs::read_to_string(&markdown).unwrap(),
            "Keep this contract."
        );
        let after = runtime.live_state().await.unwrap();
        assert!(after.sessions[&session].tasks.is_empty());
        for (id, node) in &before.nodes {
            assert_eq!(after.nodes[id].input.status, node.input.status);
        }
        let output = std::fs::read_to_string(&path).unwrap();
        assert_eq!(output, layout::reset(&original).unwrap());
        let reflow_changes = vec![DesignChange::ResetBpmnLayout {
            diagram_ref: after
                .nodes
                .values()
                .find(|n| n.input.source_id == "Start")
                .unwrap()
                .input
                .id
                .clone(),
            reflow: true,
        }];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: reflow_changes.clone(),
            },
        )
        .await
        .unwrap();
        let applied = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|d| (d.path, d.revision))
                    .collect(),
                changes: reflow_changes,
            },
        )
        .await
        .unwrap();
        assert!(applied.applied && applied.live_model_verified);
        let output = std::fs::read_to_string(&path).unwrap();
        assert_eq!(output, layout::reflow(&original).unwrap());
        assert!(
            runtime.live_state().await.unwrap().sessions[&session]
                .tasks
                .is_empty()
        );
        assert_eq!(
            std::fs::read_to_string(&markdown).unwrap(),
            "Keep this contract."
        );

        let image = render_saved(&runtime, "shop/Order/main.bpmn").unwrap();
        let list = tags(&output).unwrap();
        let first = list.iter().find(|t| t.name.ends_with("waypoint")).unwrap();
        assert!(image.svg.contains(&format!(
            "M {} {}",
            attribute(first, "x").unwrap(),
            attribute(first, "y").unwrap()
        )));
    }

    #[tokio::test]
    async fn structural_edits_layout_multiple_pools_and_message_flows_atomically() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
        std::fs::create_dir_all(dir.path().join("schematics/shop/Order/docs")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "collaboration").unwrap();
        std::fs::write(dir.path().join("schematics/main.cmmn"),r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:processTask id="OrderDefinition" ssw:architecturalName="shop.Order"/><cmmn:planItem id="Order" definitionRef="OrderDefinition"/></cmmn:definitions>"#).unwrap();
        let file = dir.path().join("schematics/shop/Order/main.bpmn");
        std::fs::write(&file, layout::reflow_fixture()).unwrap();
        let original_doc = dir.path().join("schematics/shop/Order/docs/Start.md");
        std::fs::write(&original_doc, "Preserve original behavior and Markdown.").unwrap();
        let runtime = crate::project_runtime::ProjectRuntime::load(
            dir.path(),
            LoadOptions::deterministic_test(),
        )
        .unwrap();
        runtime
            .graph
            .attach_workflow(std::sync::Arc::new(runtime.clone()))
            .await;
        let state = runtime.live_state().await.unwrap();
        let root = state
            .nodes
            .values()
            .find(|n| n.input.element_type == "bpmn")
            .unwrap()
            .input
            .id
            .clone();
        let opened = runtime
            .live_command(crate::live_sessions::Command::Open {
                chat_id: "collaboration".into(),
                name: "Collaborating services".into(),
                goal: "Add a peer and request/response messages".into(),
            })
            .await
            .unwrap();
        let session = opened["sessionId"].as_str().unwrap().to_string();
        let changes = vec![DesignChange::AddBpmnPool {
            diagram_ref: root.clone(),
            pool_id: "OtherPool".into(),
            label: "Peer service".into(),
            x: 0.,
            y: 500.,
            width: 800.,
            height: 300.,
        }];
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: changes.clone(),
            },
        )
        .await
        .unwrap();
        let applied = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|d| (d.path, d.revision))
                    .collect(),
                changes,
            },
        )
        .await
        .unwrap();
        assert!(applied.applied && applied.live_model_verified);
        let state = runtime.live_state().await.unwrap();
        let peer = state
            .nodes
            .values()
            .find(|n| n.input.source_id == "OtherPool")
            .unwrap()
            .input
            .id
            .clone();
        let mut changes = vec![];
        for (id, kind) in [
            ("PeerStart", "bpmn:StartEvent"),
            ("PeerReceive", "bpmn:ReceiveTask"),
            ("PeerEnd", "bpmn:EndEvent"),
        ] {
            changes.push(DesignChange::AddBpmnElement {
                parent_ref: peer.clone(),
                node_id: id.into(),
                bpmn_type: kind.into(),
                label: id.into(),
                markdown: "Handle the documented request exactly; café.".into(),
                event_definitions: vec![],
                x: 0.,
                y: 0.,
            });
        }
        for (id, source, target, kind) in [
            ("PeerF0", "PeerStart", "PeerReceive", "bpmn:SequenceFlow"),
            ("PeerF1", "PeerReceive", "PeerEnd", "bpmn:SequenceFlow"),
            ("Request", "Obstacle", "PeerReceive", "bpmn:MessageFlow"),
            ("Response", "PeerReceive", "Obstacle", "bpmn:MessageFlow"),
        ] {
            changes.push(DesignChange::ConnectBpmnEdge {
                parent_ref: root.clone(),
                source_ref: source.into(),
                target_ref: target.into(),
                flow_id: id.into(),
                label: id.into(),
                bpmn_type: kind.into(),
            });
        }
        let preview = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: false,
                expected_revisions: BTreeMap::new(),
                changes: changes.clone(),
            },
        )
        .await
        .unwrap();
        let applied = edit(
            &runtime,
            DesignRequest {
                session_id: session.clone(),
                scope_changes: BTreeMap::new(),
                apply: true,
                expected_revisions: preview
                    .documents
                    .into_iter()
                    .map(|d| (d.path, d.revision))
                    .collect(),
                changes,
            },
        )
        .await
        .unwrap();
        assert!(applied.applied && applied.live_model_verified);
        let xml = std::fs::read_to_string(&file).unwrap();
        let list = tags(&xml).unwrap();
        assert_eq!(
            list.iter()
                .filter(|t| t.name.ends_with("participant"))
                .count(),
            2
        );
        assert_eq!(
            list.iter()
                .filter(|t| t.name.ends_with("messageFlow"))
                .count(),
            2
        );
        assert_eq!(
            std::fs::read_to_string(&original_doc).unwrap(),
            "Preserve original behavior and Markdown."
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("schematics/shop/Order/docs/PeerReceive.md"))
                .unwrap(),
            "Handle the documented request exactly; café."
        );
        let (x1, y1, w1, h1) = bounds(&xml, "Pool").unwrap();
        let (x2, y2, w2, h2) = bounds(&xml, "OtherPool").unwrap();
        assert!(x1 + w1 <= x2 || x2 + w2 <= x1 || y1 + h1 <= y2 || y2 + h2 <= y1);
        let image = render_saved(&runtime, "shop/Order/main.bpmn").unwrap();
        assert!(image.svg.contains("stroke-dasharray"));
        assert!(image.svg.contains("message-end"));
        assert!(image.svg.contains("rotate(-90)"));
        let state = runtime.live_state().await.unwrap();
        let gate = state
            .nodes
            .values()
            .find(|n| n.input.source_id == "Gate")
            .unwrap()
            .input
            .id
            .clone();
        for (kind, source, target, reason) in [
            ("bpmn:MessageFlow", "Obstacle", "End", "different pools"),
            (
                "bpmn:SequenceFlow",
                "Gate",
                "PeerReceive",
                "cannot cross pools",
            ),
            (
                "bpmn:MessageFlow",
                "Gate",
                "PeerReceive",
                "activities, events or pools",
            ),
            (
                "bpmn:SequenceFlow",
                "OtherPool",
                "PeerReceive",
                "flow nodes",
            ),
        ] {
            let before = std::fs::read_to_string(&file).unwrap();
            let changes = vec![
                DesignChange::UpdateNode {
                    node_ref: gate.clone(),
                    label: None,
                    markdown: Some("Must not be saved".into()),
                },
                DesignChange::ConnectBpmnEdge {
                    parent_ref: root.clone(),
                    source_ref: source.into(),
                    target_ref: target.into(),
                    flow_id: "InvalidConnection".into(),
                    label: "Invalid".into(),
                    bpmn_type: kind.into(),
                },
            ];
            let result = edit(
                &runtime,
                DesignRequest {
                    session_id: session.clone(),
                    scope_changes: BTreeMap::new(),
                    apply: true,
                    expected_revisions: BTreeMap::new(),
                    changes,
                },
            )
            .await
            .unwrap_err();
            assert!(result.to_string().contains(reason));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
            assert!(
                !dir.path()
                    .join("schematics/shop/Order/docs/Gate.md")
                    .exists()
            );
        }
    }

    #[test]
    fn typed_attributes_escape_labels_and_preserve_layout() {
        let xml = "<root><task id='A' name='Old'/><layout x='80'/></root>";
        let next = set_attributes(xml, "A", &[("name", "A & B < C")]).unwrap();
        assert!(next.contains("A &amp; B &lt; C"));
        assert!(next.contains("<layout x='80'/>"));
        assert!(find(&tags(&next).unwrap(), "A").is_ok());
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FlowImage {
    pub diagram: String,
    pub revision: String,
    pub artifact_path: String,
    pub svg: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FlowImageRequest {
    pub node_ref: String,
}
fn attribute<'a>(t: &'a Tag, key: &str) -> Option<&'a str> {
    t.attrs
        .iter()
        .find(|(k, _)| k.rsplit(':').next() == Some(key))
        .map(|(_, v)| v.as_str())
}
fn bounds(xml: &str, id: &str) -> Result<(f64, f64, f64, f64)> {
    let list = tags(xml)?;
    let shape = list
        .iter()
        .find(|t| attribute(t, "bpmnElement") == Some(id) && t.name.ends_with("BPMNShape"))
        .ok_or_else(|| error("node has no saved BPMN shape"))?;
    let b = list
        .iter()
        .find(|t| t.start > shape.start && t.end < shape.end && t.name.ends_with("Bounds"))
        .ok_or_else(|| error("node shape has no bounds"))?;
    let number = |key| {
        attribute(b, key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or_else(|| error("invalid BPMN bounds"))
    };
    Ok((
        number("x")?,
        number("y")?,
        number("width")?,
        number("height")?,
    ))
}
pub async fn render(
    runtime: &crate::project_runtime::ProjectRuntime,
    request: FlowImageRequest,
) -> Result<FlowImage> {
    let (nodes, _) = runtime.graph.live_inventory().await;
    let n = nodes
        .iter()
        .find(|n| n.id == request.node_ref)
        .ok_or_else(|| error("flow image target must be a current reachable canonical node"))?;
    if !n.diagram.ends_with(".bpmn") {
        return Err(error(
            "Flow images require a saved BPMN diagram; implementation continues without an image",
        ));
    }
    render_saved(runtime, &n.diagram)
}
fn layout_number(tag: &Tag, key: &str) -> Result<f64> {
    attribute(tag, key)
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(|| error("invalid saved layout coordinate"))
}
fn svg_label(text: &str, x: f64, y: f64, width: f64, height: f64) -> String {
    let mut lines = vec![String::new()];
    let columns = (width / 6.).max(1.) as usize;
    for word in text.split_whitespace() {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && line.chars().count() + word.chars().count() + 1 > columns {
            lines.push(word.into());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    let first = y + (height - lines.len() as f64 * 14.) / 2. + 11.;
    let mut svg = format!(
        "<text text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"12\" fill=\"#111827\"><title>{}</title>",
        quick_xml::escape::escape(text)
    );
    for (i, line) in lines.iter().enumerate() {
        svg += &format!(
            "<tspan x=\"{}\" y=\"{}\">{}</tspan>",
            x + width / 2.,
            first + i as f64 * 14.,
            quick_xml::escape::escape(line)
        );
    }
    svg + "</text>"
}
fn render_saved(
    runtime: &crate::project_runtime::ProjectRuntime,
    diagram: &str,
) -> Result<FlowImage> {
    let xml = std::fs::read_to_string(runtime.app.resolve(diagram, false)?)?;
    let list = tags(&xml)?;
    let mut shapes = vec![];
    let mut width: f64 = 800.;
    let mut height: f64 = 400.;
    for t in &list {
        if !t.name.ends_with("BPMNShape") {
            continue;
        }
        let Some(id) = attribute(t, "bpmnElement") else {
            continue;
        };
        let Ok((x, y, w, h)) = bounds(&xml, id) else {
            continue;
        };
        width = width.max(x + w + 40.);
        height = height.max(y + h + 40.);
        shapes.push((id.to_string(), x, y, w, h));
    }
    if shapes.is_empty() {
        return Err(error(
            "BPMN has no saved shapes to render; implementation continues",
        ));
    }
    let mut min_x: f64 = 0.;
    let mut min_y: f64 = 0.;
    for t in &list {
        if matches!(t.name.rsplit(':').next(), Some("Bounds" | "waypoint")) {
            if let (Ok(x), Ok(y)) = (layout_number(t, "x"), layout_number(t, "y")) {
                min_x = min_x.min(x - 20.);
                min_y = min_y.min(y - 20.);
                width = width.max(
                    x + attribute(t, "width")
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(0.)
                        + 40.,
                );
                height = height.max(
                    y + attribute(t, "height")
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(0.)
                        + 40.,
                );
            }
        }
    }
    let view_width = width - min_x;
    let view_height = height - min_y;
    shapes.sort_by(|a, b| (b.3 * b.4).total_cmp(&(a.3 * a.4)));
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"{min_x} {min_y} {view_width} {view_height}\"><defs><marker id=\"arrow\" markerWidth=\"10\" markerHeight=\"10\" refX=\"9\" refY=\"3\" orient=\"auto\"><path d=\"M0,0 L0,6 L9,3 z\" fill=\"#334155\"/></marker><marker id=\"message-start\" markerWidth=\"8\" markerHeight=\"8\" refX=\"4\" refY=\"4\"><circle cx=\"4\" cy=\"4\" r=\"3\" fill=\"white\" stroke=\"#334155\"/></marker><marker id=\"message-end\" markerWidth=\"10\" markerHeight=\"10\" refX=\"9\" refY=\"5\" orient=\"auto\"><path d=\"M0,0 L9,5 L0,10\" fill=\"white\" stroke=\"#334155\"/></marker></defs><rect x=\"{min_x}\" y=\"{min_y}\" width=\"{view_width}\" height=\"{view_height}\" fill=\"white\"/>"
    );
    for (id, x, y, w, h) in &shapes {
        let t = find(&list, id)?;
        if t.name.rsplit(':').next() == Some("participant") {
            svg += &format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"white\" stroke=\"#334155\"/>"
            );
            if attribute(t, "isHorizontal") != Some("false") {
                // The layout engine reserves a 30px participant header on the
                // left. Keep title text there so it cannot collide with messages.
                svg += &format!(
                    "<path d=\"M {} {} L {} {}\" stroke=\"#334155\" fill=\"none\"/>",
                    x + 30.,
                    y,
                    x + 30.,
                    y + h
                );
                svg += &format!(
                    "<g transform=\"translate({} {}) rotate(-90)\">",
                    x + 15.,
                    y + h / 2.
                );
                svg += &svg_label(
                    attribute(t, "name").unwrap_or(id),
                    -(h - 16.) / 2.,
                    -14.,
                    h - 16.,
                    28.,
                );
                svg += "</g>";
            } else {
                svg += &svg_label(
                    attribute(t, "name").unwrap_or(id),
                    x + 8.,
                    y + 4.,
                    w - 16.,
                    28.,
                );
            }
        }
    }
    for edge in list
        .iter()
        .filter(|t| t.name.rsplit(':').next() == Some("BPMNEdge"))
    {
        let points = list
            .iter()
            .filter(|t| {
                t.start > edge.start
                    && t.end < edge.end
                    && t.name.rsplit(':').next() == Some("waypoint")
            })
            .map(|t| Ok((layout_number(t, "x")?, layout_number(t, "y")?)))
            .collect::<Result<Vec<_>>>()?;
        if points.len() < 2 {
            continue;
        }
        let path = points
            .iter()
            .enumerate()
            .map(|(i, (x, y))| format!("{} {x} {y}", if i == 0 { "M" } else { "L" }))
            .collect::<Vec<_>>()
            .join(" ");
        let message = attribute(edge, "bpmnElement")
            .and_then(|id| find(&list, id).ok())
            .is_some_and(|t| t.name.rsplit(':').next() == Some("messageFlow"));
        let style = if message {
            "stroke-dasharray=\"8 5\" marker-start=\"url(#message-start)\" marker-end=\"url(#message-end)\""
        } else {
            "marker-end=\"url(#arrow)\""
        };
        svg += &format!(
            "<path d=\"{path}\" fill=\"none\" stroke=\"#334155\" stroke-width=\"2\" {style}/>"
        );
        if let Some(id) = attribute(edge, "bpmnElement") {
            let semantic = find(&list, id)?;
            if let Some(label) = list.iter().find(|t| {
                t.start > edge.start
                    && t.end < edge.end
                    && t.name.rsplit(':').next() == Some("BPMNLabel")
            }) {
                if let Some(b) = list.iter().find(|t| {
                    t.start > label.start
                        && t.end < label.end
                        && t.name.rsplit(':').next() == Some("Bounds")
                }) {
                    svg += &svg_label(
                        attribute(semantic, "name").unwrap_or(""),
                        layout_number(b, "x")?,
                        layout_number(b, "y")?,
                        layout_number(b, "width")?,
                        layout_number(b, "height")?,
                    );
                }
            }
        }
    }
    for (id, x, y, w, h) in shapes {
        let t = find(&list, &id)?;
        if t.name.rsplit(':').next() == Some("participant") {
            continue;
        }
        let status = attribute(t, "implementationStatus").unwrap_or("closed");
        let fill = match status {
            "open" => "#62c88a",
            "in-progress" => "#f2a65a",
            _ => "#ffffff",
        };
        let kind = t.name.rsplit(':').next().unwrap_or("");
        if kind.ends_with("Event") {
            svg += &format!(
                "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{fill}\" stroke=\"#334155\" stroke-width=\"2\"/>",
                x + w / 2.,
                y + h / 2.,
                w / 2.,
                h / 2.
            );
        } else if kind.ends_with("Gateway") {
            svg += &format!(
                "<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"{fill}\" stroke=\"#334155\"/>",
                x + w / 2.,
                y,
                x + w,
                y + h / 2.,
                x + w / 2.,
                y + h,
                x,
                y + h / 2.
            );
        } else {
            svg += &format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" fill=\"{fill}\" stroke=\"#334155\" stroke-width=\"2\"/>"
            );
        }
        let external = list
            .iter()
            .find(|t| {
                t.name.rsplit(':').next() == Some("BPMNShape")
                    && attribute(t, "bpmnElement") == Some(id.as_str())
            })
            .and_then(|shape| {
                list.iter().find(|t| {
                    t.start > shape.start
                        && t.end < shape.end
                        && t.name.rsplit(':').next() == Some("BPMNLabel")
                })
            })
            .and_then(|label| {
                list.iter().find(|t| {
                    t.start > label.start
                        && t.end < label.end
                        && t.name.rsplit(':').next() == Some("Bounds")
                })
            });
        if let Some(b) = external {
            svg += &svg_label(
                attribute(t, "name").unwrap_or(&id),
                layout_number(b, "x")?,
                layout_number(b, "y")?,
                layout_number(b, "width")?,
                layout_number(b, "height")?,
            );
        } else {
            svg += &svg_label(
                attribute(t, "name").unwrap_or(&id),
                x + 4.,
                y + 4.,
                w - 8.,
                h - 8.,
            );
        }
    }
    svg += "</svg>";
    let revision = crate::content_revision(xml.as_bytes());
    let directory = runtime.project.join(".ss/workflows/previews");
    std::fs::create_dir_all(&directory)?;
    let path = directory.join(format!("{}.svg", revision.trim_start_matches("sha256:")));
    std::fs::write(&path, &svg)?;
    Ok(FlowImage {
        diagram: diagram.into(),
        revision,
        artifact_path: path.to_string_lossy().into_owned(),
        svg,
    })
}
