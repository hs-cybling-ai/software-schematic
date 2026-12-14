//! Native coding processes execute one focused task. The runtime owns the queue,
//! so a worker never has to approve MCP bookkeeping before it can write code.
use crate::{
    Result,
    live_sessions::{Command as Action, ScopedTask, Store, TaskDecision, TaskState},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
struct Job {
    child: Child,
    worker_id: String,
    provider: String,
    task_id: String,
    attempt_id: String,
    result_path: PathBuf,
    output: WorkerOutput,
    phase: String,
    context: Value,
}
// The child's stdout must not depend on a live parent-side pipe reader.
// Use separate file descriptions: cloning the writer would share its cursor
// with the reader and cause polling to skip events or overwrite output.
struct WorkerOutput {
    path: PathBuf,
    reader: fs::File,
    pending: Vec<u8>,
}
impl WorkerOutput {
    fn create(path: PathBuf) -> Result<(Self, Stdio)> {
        let writer = fs::File::create(&path)?;
        let reader = fs::File::open(&path)?;
        Ok((
            Self {
                path,
                reader,
                pending: vec![],
            },
            Stdio::from(writer),
        ))
    }
    fn events(&mut self, finished: bool) -> Result<Vec<Value>> {
        self.reader.read_to_end(&mut self.pending)?;
        let end = if finished {
            self.pending.len()
        } else {
            self.pending
                .iter()
                .rposition(|b| *b == b'\n')
                .map_or(0, |i| i + 1)
        };
        let events = self.pending[..end]
            .split(|b| *b == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect();
        self.pending.drain(..end);
        Ok(events)
    }
}
#[derive(Default)]
pub struct NativeBuilders {
    jobs: BTreeMap<String, Vec<Job>>,
    seen: BTreeMap<String, u64>,
}
pub struct LaunchState {
    pub session_id: String,
    pub running: usize,
    pub diagnostic: Option<String>,
    pub stopped_workers: Vec<String>,
    pub failed_workers: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeResult {
    outcome: String,
    summary: String,
    checks: Vec<String>,
    changed_paths: Vec<String>,
    question: Option<String>,
    decisions: Vec<TaskDecision>,
    additions: Vec<ScopedTask>,
}
fn result_schema() -> Value {
    let string = json!({"type":"string"});
    let strings = json!({"type":"array","items":{"type":"string"}});
    json!({"type":"object","additionalProperties":false,"required":["outcome","summary","checks","changedPaths","question","decisions","additions"],"properties":{
     "outcome":{"type":"string","enum":["complete","evaluated","question","failed"]},"summary":string,"checks":strings,"changedPaths":strings,"question":{"type":["string","null"]},
     "decisions":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["taskId","valid","description","dependsOn"],"properties":{"taskId":{"type":"string"},"valid":{"type":"boolean"},"description":{"type":["string","null"]},"dependsOn":{"type":["array","null"],"items":{"type":"string"}}}}},
     "additions":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["scopeOfChange","description","dependsOn"],"properties":{"scopeOfChange":{"type":"string"},"description":{"type":"string"},"dependsOn":{"type":"array","items":{"type":"string"}}}}}
    }})
}
fn worker_command(
    provider: &str,
    project: &Path,
    context: &Value,
    schema: &Path,
    result: &Path,
) -> Command {
    let evaluating = context["task"]["purpose"] == "evaluate";
    let prompt = format!(
        "You are a Low-thinking implementation subagent. The controller/runtime has ALREADY claimed and authorized the single task below. It owns all queue bookkeeping. Do not invoke build, launch agents, call Software Schematic MCP tools, write workflow metadata, or create plans. Work only on the supplied scope using normal file/code tools. Goals can predate design; evaluate and implement only the published scoped nodes supplied by the runtime. Waiting for design is normal: never synthesize coding or fixture requirements from a goal alone. Verified design publication supplies future evaluation work automatically under the same goal IDs. Runtime code, deployment/setup scripts, fixtures, and tests use one documented delivery process. Design describes and validates their major steps, branches, service pools, node details, prerequisites, inputs/configuration, expected outputs, failure outcomes, and execution boundaries before publishing the work. A goal or task is a scope selector, not a substitute for that contract. Module unit tests remain within their documented module activities; standalone E2E and deployment/setup procedures have decomposed BPMN flows. Node documentation identifies the maintained script or test entry point, versioned inputs, target environment, bounded checks and repeatable invocation. Markdown supplements the flow; a single catch-all node cannot hide a deployment or test procedure. Build compares each published runtime, deployment, or test flow with its implementation, reconciles the actual gaps, scopes work to all active tracked goals, and uses the same dependency-aware parallel engine for all of them. Execute the documented version-controlled entry points and configurations and capture the actual outcomes against their nodes. Do not improvise undocumented deployment commands, live-state edits, one-off repairs, fixture recipes, or test expectations to get past a blocker. When a prerequisite or setup defect causes a failure, document and correct the owning reproducible setup/deployment/fixture script through design and scoped build work, retaining its regression evidence; do not insert a workaround in an unrelated feature or silently mutate the environment. A changed procedure is documented before it is executed. Safe read-only inspection and routine module checks already covered by node acceptance details do not require a diagram node for every tool call. Design owns publication validation; build does not repeat a whole-design gate or stop independent already-defined work. Use real parallel capacity for independent code tasks and independent documented executions, with explicit ownership of files, fixtures, environments and mutable resources; serialize conflicts. Preserve additive goals, valid task IDs, authorization boundaries and passing evidence, avoid redundant approvals, and stop at the documented completion or bounded blocked outcome. Report gaps back to the owning production or procedure design so every delivered result is understandable and reproducible from the complete diagram set and maintained artifacts. Diagram paths in context are relative to schematics/. Implement exactly the design or explicit goal task with the smallest code and minimal documentation; do not invent features, persistence, failure flows, retries, or hardening. Read attached system-pool Markdown for configuration. Run only focused relevant checks with finite timeouts and retry limits; reuse passing evidence for unchanged inputs and finish when goal criteria pass. BPMN test flows mean core E2E system scenarios, with scripted fixture setup first, reusable fixture lifecycle/isolation, and separate packages excluded from production. Module unit tests remain in modules and need no separate BPMN flow. Do not run speculative or repeated full suites or request routine per-step approvals. Use the union of active context.goals as the execution boundary and completion criteria; context.goal summarizes that union for older clients. A newly added test or build goal never cancels other active goals. Preserve separate goal outcomes and evidence. Completed and replaced goals are retained history, not new work. Every test-execution goal must deliver a developer-facing test report, including failed, partial, or blocked runs. The controller aggregates worker evidence and presents the report in the developer conversation, with a link to any saved report artifact; internal logs, persisted evidence, or a dispatch acknowledgement alone are not delivery. Include the tested feature and goal, production/test revisions, environment and fixture identity/version, actual commands, and a scenario table showing objective, expected outcome, observed outcome, passed/failed/blocked/not-run verdict, and evidence references. Preserve first-failure and rerun history; do not expose secrets or dump full tool output. A run with no observed gaps must state the tested scope and coverage limits, not claim the entire system is correct. Include a distinct gaps and design-feedback section. Give each finding a stable report-local ID, readable test scenario and production node/pool/parent-feature links, expected versus observed behavior, reproducible evidence, impact on the stated goal, and a concrete recommendation or unresolved design decision. Distinguish production implementation gaps, production design ambiguity/conflicts or missing flow coverage, and fixture/runner/environment issues. Provide a concise handoff the developer can supply to design, retaining the finding IDs and evidence links; sponsor findings should point to the relevant birth activities and storage findings to the relevant memory/storage activities. Report gaps without inventing answers or silently changing the production design or test expectations. Design consumes this report through its normal ambiguity resolution, diagram expansion and validation workflow, and publishes authorized corrections; those corrections trigger gap/task reevaluation. A bounded test run can finish with a failing or blocked report without claiming feature completion. Deliver the report rather than indefinitely pursuing all reported fixes or automatically expanding test scope. Test packages are buildable and executable software. A test build goal may explicitly require compiling the tests, preparing the documented fixtures, and executing the named scenarios; compilation alone does not satisfy an execution goal. Run an explicitly requested fresh test execution even when older passing evidence exists, within the documented environment, permissions, timeouts and retry limits. For E2E system tests, use the designed core-use-case BPMN flow and separate test package; module unit tests remain with their production modules. Record each scenario's objective, fixture identity/version, tested production revision, actual command, expected versus observed result, and terminal outcome (passed, failed, or blocked/not run). A missing fixture or unavailable environment is a concrete blocked outcome, never a pass or a reason for an unbounded retry loop. Test execution feeds the production design/build loop. Link each test scenario and finding to the tested production activities, parent feature, interfaces and pools, not only to the test node. If observed production code deviates from an unambiguous published contract, reconcile a focused implementation gap task against that production node and retain the failing evidence. If results reveal missing, ambiguous, or contrary expected behavior, record evidence-backed design guidance for the production feature and let design resolve ambiguity, expand/validate the diagrams, and publish the correction; do not silently rewrite expectations or infer new production behavior from a failing assertion. Fixture or runner defects remain scoped to their own test nodes unless evidence identifies a production defect. Findings are actionable guidance, not automatic user questions: ask only when a material design choice or unresolved contrary guidance needs the developer. Published production-documentation changes trigger affected gap analysis and task reconciliation asynchronously; keep independent work running. Reexecute only scenarios invalidated by the resulting implementation, fixture, or contract change, and finish the test goal at its named outcomes. For example, sponsor-test outcomes can guide Sponsor Birth design, and storage-test outcomes can guide memory/storage design, preserving the scenario-to-feature links and original evidence. An execute-tests goal authorizes its normal bounded test commands without routine per-command approvals; it does not override an existing explicit live-operation gate. Diagram validation and expansion belong to design's ambiguity evaluation and publication workflow. Build consumes the current published contract, compares code against it, reconciles goal-scoped tasks, and continues parallel execution; it does not revalidate diagram completeness or require a design-quality approval before each task. If gap analysis exposes missing behavior, contrary guidance, or a legacy diagram-quality issue, send a focused finding to design for repair without pausing the build, discarding valid work, or withholding already-defined tasks solely because of diagram quality. Continue to implement the explicit published behavior; do not invent undocumented behavior. Published design corrections asynchronously reevaluate affected task scopes. Keep implementation and core E2E evidence traceable to their published diagrams and nodes. A build goal narrows continuous execution; it does not introduce another diagram-validation gate. Return an implementation question only for unresolved contrary guidance found by gap analysis after consulting node, connected and parent documentation and repository evidence; choose routine implementation details autonomously. Missing behavioral documentation is design work, not permission to invent behavior. The runtime will ask the controller and assign another ready task. Reuse an accepted answer in context.questions rather than asking again. For purpose evaluate, ALWAYS inspect existing source against node.input.markdown and linked context to find missing behavior. The relatedTasks list contains only existing implementation tasks: assess their continuing validity using decisions, retaining valid running/completed scopes. Recheck blocked scopes against current source and prior evidence instead of treating old blockers as current facts. For a retained scope, decisions.dependsOn may replace obsolete dependency edges with existing non-cancelled task IDs; use null to preserve dependencies. Never remove a prerequisite without evidence that it is satisfied or superseded. An EMPTY relatedTasks list means no existing tasks to assess; it does NOT mean the node is implemented or no work is needed. Return empty decisions in that case. Compare gaps to context.goal before adding work: add only missing documented behavior required by that goal and its necessary dependencies. Report unrelated gaps as deferred findings in summary, without executable additions; do not expand into retired or unrelated flows. Record actual implementation prerequisites as dependency edges rather than only blocker prose; the runtime automatically reanalyzes blocked work when those prerequisite inputs change. In additions.dependsOn, use an existing task ID or the exact scopeOfChange of an earlier addition in the same result. Never put the evaluation task itself in decisions. Return outcome evaluated with concise assessment evidence, decisions, and additions; do not edit source during evaluation. Already-running documented behavior needs no new task. For coding/goal work return complete with actual check evidence and changedPaths. Use null question and empty arrays where unused. Return only the required final JSON result.\nAssigned focused context:\n{}",
        serde_json::to_string(context).unwrap()
    );
    let mut command = Command::new(provider);
    if provider == "codex" {
        command
            .args([
                "exec",
                "--ephemeral",
                "--ignore-user-config",
                "--sandbox",
                if evaluating {
                    "read-only"
                } else {
                    "workspace-write"
                },
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "model_reasoning_effort=\"low\"",
                "--skip-git-repo-check",
                "--color",
                "never",
                "--json",
                "--output-schema",
            ])
            .arg(schema)
            .arg("--output-last-message")
            .arg(result);
        command.arg("-c").arg(format!(
            "mcp_servers.software_schematic.command={}",
            serde_json::to_string(&project.join("ssw").to_string_lossy()).unwrap()
        ));
        command
            .args(["-c", "mcp_servers.software_schematic.enabled=false"])
            .arg(&prompt);
    } else {
        command
            .args([
                "-p",
                "--effort",
                "low",
                "--permission-mode",
                "acceptEdits",
                "--no-session-persistence",
                "--output-format",
                "json",
                "--json-schema",
            ])
            .arg(result_schema().to_string())
            .arg("--disallowedTools")
            .arg("mcp__software_schematic__*")
            .arg(&prompt);
    }
    command.current_dir(project).stdin(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
}
fn still_owns(store: &Store, session: &str, job: &Job) -> bool {
    store
        .state
        .sessions
        .get(session)
        .and_then(|s| s.tasks.get(&job.task_id))
        .and_then(|t| t.attempt.as_ref())
        .is_some_and(|a| a.id == job.attempt_id && !a.revoked)
}
fn block(store: &mut Store, session: &str, job: &Job, message: &str) -> Result<()> {
    store.transaction(|state| {
        if let Some(t) = state
            .sessions
            .get_mut(session)
            .and_then(|s| s.tasks.get_mut(&job.task_id))
        {
            if t.attempt.as_ref().is_some_and(|a| a.id == job.attempt_id) {
                let mut a = t.attempt.take().unwrap();
                a.revoked = true;
                a.stop_acknowledged = true;
                t.attempts.push(a);
                t.state = TaskState::Blocked;
                t.blocker = Some(format!("Native runner failure: {message}"));
            }
        }
        Ok(())
    })
}
fn activity(store: &mut Store, session: &str, job: &Job, phase: &str) -> Result<()> {
    let label = job.context["task"]["label"]
        .as_str()
        .unwrap_or("current task");
    store.command(Action::Activity {
        session_id: session.into(),
        task_id: job.task_id.clone(),
        attempt_id: job.attempt_id.clone(),
        phase: phase.into(),
        message: format!(
            "{} — {label}",
            match phase {
                "checking" => "Checking",
                "authoring" => "Writing",
                _ => "Evaluating",
            }
        ),
    })?;
    Ok(())
}
fn finish(store: &mut Store, session: &str, job: &Job) -> Result<()> {
    if job.provider == "claude" {
        fs::copy(&job.output.path, &job.result_path)?;
    }
    let bytes = fs::read(&job.result_path)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|e| crate::Error::Message(format!("Native worker result: {e}")))?;
    let value = value.get("structured_output").unwrap_or(&value).clone();
    let result: NativeResult = serde_json::from_value(value)
        .map_err(|e| crate::Error::Message(format!("Native worker result: {e}")))?;
    apply_result(
        store,
        session,
        &job.task_id,
        &job.attempt_id,
        &job.context,
        result,
    )
}
fn apply_result(
    store: &mut Store,
    session: &str,
    task_id: &str,
    attempt_id: &str,
    context: &Value,
    result: NativeResult,
) -> Result<()> {
    // A completed native process and parsed result are evidence of execution even
    // when its startup was too fast to be observed by a polling client.
    let label = context["task"]["label"].as_str().unwrap_or("current task");
    store.command(Action::Activity {
        session_id: session.into(),
        task_id: task_id.into(),
        attempt_id: attempt_id.into(),
        phase: "checking".into(),
        message: format!("Checking — {label}"),
    })?;
    if result.outcome == "question" {
        store.command(Action::Ask {
            session_id: session.into(),
            task_id: task_id.into(),
            attempt_id: attempt_id.into(),
            question: result
                .question
                .filter(|q| !q.trim().is_empty())
                .ok_or_else(|| {
                    crate::Error::Message("Native worker returned an empty question".into())
                })?,
        })?;
        return Ok(());
    }
    if result.outcome == "evaluated" {
        let node = context["node"]["input"]["id"]
            .as_str()
            .ok_or_else(|| crate::Error::Message("Evaluation has no node".into()))?;
        let generation = context["node"]["generation"].as_u64().unwrap_or(0);
        store.command(Action::ReconcileTasks {
            session_id: session.into(),
            node_ref: node.into(),
            generation,
            decisions: result.decisions,
            additions: result.additions,
        })?;
    }
    store.command(Action::Result {
        session_id: session.into(),
        task_id: task_id.into(),
        attempt_id: attempt_id.into(),
        outcome: if matches!(result.outcome.as_str(), "complete" | "evaluated") {
            "satisfied"
        } else {
            "failed"
        }
        .into(),
        checks: if result.outcome == "evaluated" && result.checks.is_empty() {
            vec![format!("Design assessment: {}", result.summary)]
        } else {
            result.checks
        },
        summary: result.summary,
        changed_paths: result.changed_paths,
    })?;
    Ok(())
}
fn recover_completed_receipts(project: &Path, store: &mut Store) -> Result<()> {
    let recoverable: Vec<_> = store
        .state
        .sessions
        .values()
        .flat_map(|session| {
            session.tasks.values().filter_map(|task| {
                let attempt = task.attempt.as_ref()?;
                (attempt.worker_id.starts_with("ssw-native-")
                    && attempt.acknowledged
                    && !attempt.revoked
                    && !task.needs_evaluation)
                    .then(|| (session.id.clone(), task.clone(), attempt.clone()))
            })
        })
        .collect();
    for (session_id, task, attempt) in recoverable {
        let result_path = project
            .join(".ss/run/build-workers")
            .join(format!("{}.result.json", attempt.worker_id));
        if fs::metadata(&result_path).map_or(true, |metadata| metadata.len() == 0) {
            continue;
        }
        // A stale or malformed receipt must not abort every session's tick.
        // Retire the failed claim once, retaining its evidence and diagnostics.
        let recovered = (|| -> Result<()> {
            let bytes = fs::read(&result_path)?;
            let value: Value = serde_json::from_slice(&bytes)
                .map_err(|e| crate::Error::Message(format!("Native worker result: {e}")))?;
            let value = value.get("structured_output").unwrap_or(&value).clone();
            let result: NativeResult = serde_json::from_value(value)
                .map_err(|e| crate::Error::Message(format!("Native worker result: {e}")))?;
            let node = task
                .node_ref
                .as_ref()
                .and_then(|id| store.state.nodes.get(id))
                .cloned();
            let context = json!({"task":task,"node":node});
            apply_result(store, &session_id, &task.id, &attempt.id, &context, result)
        })();
        if let Err(error) = recovered {
            store.transaction(|state| {
                let task = state
                    .sessions
                    .get_mut(&session_id)
                    .unwrap()
                    .tasks
                    .get_mut(&task.id)
                    .unwrap();
                if let Some(mut attempt) = task.attempt.take() {
                    attempt.revoked = true;
                    attempt.stop_acknowledged = true;
                    task.attempts.push(attempt);
                }
                task.state = TaskState::Blocked;
                task.blocker = Some(format!("Native runner failure: receipt recovery: {error}"));
                Ok(())
            })?;
        }
    }
    Ok(())
}
// Match Claim's persisted task/scope selectors before allocating a native
// worker. An unrelated ready task must not create endless idle registrations
// when the selected task is complete, blocked or outside the selected scope.
fn native_selected_work_ready(
    state: &crate::live_sessions::LiveState,
    session: &crate::live_sessions::Session,
) -> bool {
    session.tasks.values().any(|task| {
        task.state == TaskState::Pending
            && !session.awaiting_answer_documentation(task)
            && !task.needs_evaluation
            && session
                .execution_task_id
                .as_ref()
                .is_none_or(|id| task.id == *id)
            && session.execution_scope_ref.as_ref().is_none_or(|scope| {
                task.node_ref.as_ref() == Some(scope)
                    || task.node_ref.as_ref().is_some_and(|node| {
                        state
                            .scope_members
                            .get(scope)
                            .is_some_and(|members| members.contains(node))
                    })
                    || task.system_refs.iter().any(|id| id == scope)
            })
            && task.depends_on.iter().all(|id| {
                session
                    .tasks
                    .get(id)
                    .is_some_and(|dependency| dependency.state == TaskState::Complete)
            })
    })
}

fn native_dispatch_ready(
    state: &crate::live_sessions::LiveState,
    session: &crate::live_sessions::Session,
) -> bool {
    session.execution_request > 0
        && !session.paused
        && session.has_active_goals()
        && !session
            .tasks
            .values()
            .filter_map(|task| task.attempt.as_ref())
            .any(|attempt| !attempt.worker_id.starts_with("ssw-native-"))
        && native_selected_work_ready(state, session)
}

impl NativeBuilders {
    pub fn sync(
        &mut self,
        project: &Path,
        provider: Option<&str>,
        store: &mut Store,
    ) -> Result<Vec<LaunchState>> {
        recover_completed_receipts(project, store)?;
        let sessions: Vec<_> = store.state.sessions.values().cloned().collect();
        let mut updates = vec![];
        for session in sessions {
            let id = &session.id;
            let new_request = self.seen.get(id) != Some(&session.execution_request);
            if new_request {
                // Retry infrastructure failures only after an explicit execution
                // request, preserving task identity, past attempts and evidence.
                // Domain/design questions must remain blocked until answered.
                if session.execution_request > 0 && !session.paused {
                    store.transaction(|state| {
                        for task in state.sessions.get_mut(id).unwrap().tasks.values_mut() {
                            let runner_failure = task.blocker.as_deref().is_some_and(|message| {
                                [
                                    "Native runner failure:",
                                    "native codex exited with",
                                    "native claude exited with",
                                    "Native worker result:",
                                    "Cannot start native",
                                    "Native worker status unavailable:",
                                ]
                                .iter()
                                .any(|prefix| message.starts_with(prefix))
                            });
                            if task.state == TaskState::Blocked && runner_failure {
                                task.state = TaskState::Pending;
                                task.blocker = None;
                            }
                        }
                        Ok(())
                    })?;
                }
            }
            self.seen.insert(id.clone(), session.execution_request);
            let mut diagnostic = if new_request {
                None
            } else {
                session.launch_diagnostic.clone()
            };
            let mut stopped = vec![];
            let mut failed = vec![];
            let mut retained = vec![];
            for mut job in self.jobs.remove(id).unwrap_or_default() {
                if session.paused || !still_owns(store, id, &job) {
                    stop(&mut job);
                    stopped.push(job.worker_id);
                    continue;
                }
                // Native events report actual model/command activity, without LLM bookkeeping calls.
                let events = match job.output.events(false) {
                    Ok(events) => events,
                    Err(error) => {
                        let message = format!(
                            "Cannot read native worker output {}: {error}",
                            job.output.path.display()
                        );
                        stop(&mut job);
                        block(store, id, &job, &message)?;
                        diagnostic = Some(message);
                        failed.push(job.worker_id);
                        continue;
                    }
                };
                for event in events {
                    let kind = event["type"].as_str().unwrap_or("");
                    let item = event["item"]["type"].as_str().unwrap_or("");
                    let phase = if job.context["task"]["purpose"] == "evaluate"
                        && (item == "command_execution" || kind == "turn.started")
                    {
                        Some("evaluating")
                    } else if item == "command_execution" {
                        let cmd = event["item"]["command"].as_str().unwrap_or("");
                        if cmd.contains("test") || cmd.contains("check") || cmd.contains("assert") {
                            Some("checking")
                        } else {
                            Some("evaluating")
                        }
                    } else if item == "file_change" {
                        Some("authoring")
                    } else if kind == "turn.started" {
                        Some("evaluating")
                    } else {
                        None
                    };
                    if let Some(phase) = phase {
                        if job.phase != phase {
                            if activity(store, id, &job, phase).is_ok() {
                                job.phase = phase.into();
                            }
                        }
                    }
                }
                match job.child.try_wait() {
                    Ok(None) => retained.push(job),
                    Ok(Some(status)) => {
                        if status.success()
                            && store.state.sessions[id].tasks[&job.task_id].needs_evaluation
                        {
                            store.transaction(|state| {
                                let task = state
                                    .sessions
                                    .get_mut(id)
                                    .unwrap()
                                    .tasks
                                    .get_mut(&job.task_id)
                                    .unwrap();
                                task.state = TaskState::Dispatched;
                                if let Some(attempt) = &mut task.attempt {
                                    attempt.phase = "awaiting-evaluation".into();
                                    attempt.activity =
                                        "Code finished; evaluating updated design scope".into();
                                }
                                Ok(())
                            })?;
                            job.phase = "awaiting-evaluation".into();
                            retained.push(job);
                            continue;
                        }
                        let result = if status.success() {
                            job.output
                                .events(true)
                                .and_then(|_| finish(store, id, &job))
                        } else {
                            Err(crate::Error::Message(format!(
                                "native {} exited with {status}",
                                job.provider
                            )))
                        };
                        if let Err(error) = result {
                            let message = format!(
                                "{error}; inspect .ss/run/build-workers and the focused task"
                            );
                            block(store, id, &job, &message)?;
                            diagnostic = Some(message);
                            failed.push(job.worker_id);
                        }
                    }
                    Err(error) => {
                        let message = format!("Native worker status unavailable: {error}");
                        block(store, id, &job, &message)?;
                        diagnostic = Some(message);
                        failed.push(job.worker_id);
                    }
                }
            }
            // A failed worker blocks its own task. Keep filling free capacity
            // with independent work; Claim enforces task dependencies.
            if native_dispatch_ready(&store.state, &store.state.sessions[id]) && !cfg!(test) {
                if let Some(provider) = provider.filter(|p| matches!(*p, "codex" | "claude")) {
                    let limit = std::thread::available_parallelism()
                        .map_or(4, |n| n.get())
                        .min(session.concurrency);
                    let directory = project.join(".ss/run/build-workers");
                    fs::create_dir_all(&directory)?;
                    let schema = directory.join("result.schema.json");
                    if !schema.exists() {
                        fs::write(
                            &schema,
                            serde_json::to_vec_pretty(&result_schema()).unwrap(),
                        )?;
                    }
                    // Launch at most one new process per tick. Each claim is
                    // durable; releasing the store between ticks lets MCP/UI
                    // commands observe progress instead of waiting for a batch.
                    let mut dispatched = 0;
                    while retained
                        .iter()
                        .filter(|job| job.phase != "awaiting-evaluation")
                        .count()
                        < limit
                        && dispatched < 1
                    {
                        let current = &store.state.sessions[id];
                        if !native_selected_work_ready(&store.state, current) {
                            break;
                        }
                        let worker_id = format!(
                            "ssw-native-{}-{}-{}-{}",
                            &id[..12],
                            session.execution_request,
                            now(),
                            retained.len()
                        );
                        store.command(Action::RegisterWorker {
                            worker_id: worker_id.clone(),
                            provider: provider.into(),
                            capacity: 1,
                            remote: false,
                        })?;
                        let context = store.command(Action::Claim {
                            session_id: id.clone(),
                            worker_id: worker_id.clone(),
                            task_id: None,
                            scope_ref: None,
                        })?;
                        let Some(task_id) = context["task"]["id"].as_str().map(str::to_string)
                        else {
                            break;
                        };
                        let attempt_id = context["task"]["attempt"]["id"]
                            .as_str()
                            .unwrap()
                            .to_string();
                        let result_path = directory.join(format!("{worker_id}.result.json"));
                        let mut command =
                            worker_command(provider, project, &context, &schema, &result_path);
                        command.stderr(Stdio::from(fs::File::create(
                            directory.join(format!("{worker_id}.stderr")),
                        )?));
                        let (output, stdout) = WorkerOutput::create(
                            directory.join(format!("{worker_id}.stdout.jsonl")),
                        )?;
                        command.stdout(stdout);
                        match command.spawn() {
                            Ok(child) => {
                                dispatched += 1;
                                retained.push(Job {
                                    child,
                                    worker_id,
                                    provider: provider.into(),
                                    task_id,
                                    attempt_id,
                                    result_path,
                                    output,
                                    phase: "dispatched".into(),
                                    context,
                                });
                            }
                            Err(error) => {
                                store.transaction(|state| {
                                    let task = state
                                        .sessions
                                        .get_mut(id)
                                        .unwrap()
                                        .tasks
                                        .get_mut(&task_id)
                                        .unwrap();
                                    if let Some(mut a) = task.attempt.take() {
                                        a.revoked = true;
                                        a.stop_acknowledged = true;
                                        task.attempts.push(a);
                                    }
                                    task.state = TaskState::Blocked;
                                    task.blocker =
                                        Some(format!("Cannot start native {provider}: {error}"));
                                    Ok(())
                                })?;
                                diagnostic = Some(format!(
                                    "Cannot start native {provider}: {error}; use the connected controller's native background agents"
                                ));
                                break;
                            }
                        }
                    }
                } else {
                    diagnostic=Some("No native coding CLI configured; use the connected Codex/Dot controller's background agents".into());
                }
            }
            let count = retained
                .iter_mut()
                .map(|job| job.child.try_wait().is_ok_and(|status| status.is_none()))
                .filter(|running| *running)
                .count();
            self.jobs.insert(id.clone(), retained);
            updates.push(LaunchState {
                session_id: id.clone(),
                running: count,
                diagnostic,
                stopped_workers: stopped,
                failed_workers: failed,
            });
        }
        Ok(updates)
    }
    pub fn stop_all(&mut self) -> Result<()> {
        for jobs in self.jobs.values_mut() {
            for job in jobs.iter_mut() {
                stop(job);
            }
            jobs.clear();
        }
        Ok(())
    }
}
fn stop(job: &mut Job) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &format!("-{}", job.child.id())])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = job.child.kill();
    let _ = job.child.wait();
}
impl Drop for NativeBuilders {
    fn drop(&mut self) {
        let _ = self.stop_all();
    }
}
#[cfg(test)]
mod tests {

    #[test]
    fn native_readiness_matches_claim_focus_before_worker_registration() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path(), "native-focus").unwrap();
        let opened = store
            .command(Action::Open {
                chat_id: "chat".into(),
                name: "Focused build".into(),
                goal: "Run selected work".into(),
            })
            .unwrap();
        let session = opened["sessionId"].as_str().unwrap().to_string();
        let mut ids = vec![];
        for name in ["selected", "unrelated"] {
            let added = store
                .command(Action::AddGoalTask {
                    session_id: session.clone(),
                    scope_of_change: name.into(),
                    description: name.into(),
                    system_refs: vec![],
                    depends_on: vec![],
                })
                .unwrap();
            ids.push(added["taskId"].as_str().unwrap().to_string());
        }
        store
            .command(Action::RegisterWorker {
                worker_id: "ssw-native-parity".into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        for status in [
            TaskState::Complete,
            TaskState::Blocked,
            TaskState::Cancelled,
        ] {
            let current = store.state.sessions.get_mut(&session).unwrap();
            current.execution_task_id = Some(ids[0].clone());
            current.tasks.get_mut(&ids[0]).unwrap().state = status;
            assert!(!native_selected_work_ready(
                &store.state,
                &store.state.sessions[&session]
            ));
            let claim = store
                .command(Action::Claim {
                    session_id: session.clone(),
                    worker_id: "ssw-native-parity".into(),
                    task_id: None,
                    scope_ref: None,
                })
                .unwrap();
            assert_eq!(claim["waiting"], "selected work cannot run");
            assert_eq!(
                store.state.workers.len(),
                1,
                "idle polling must not grow worker history"
            );
        }
        let current = store.state.sessions.get_mut(&session).unwrap();
        current.execution_task_id = None;
        current.execution_scope_ref = Some("other-pool".into());
        assert!(!native_selected_work_ready(
            &store.state,
            &store.state.sessions[&session]
        ));
        let current = store.state.sessions.get_mut(&session).unwrap();
        current.execution_scope_ref = None;
        current.execution_task_id = Some(ids[1].clone());
        assert!(native_selected_work_ready(
            &store.state,
            &store.state.sessions[&session]
        ));
        let claim = store
            .command(Action::Claim {
                session_id: session,
                worker_id: "ssw-native-parity".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(claim["task"]["id"], ids[1]);
    }

    use super::*;
    use std::io::Write;

    #[test]
    fn output_tailing_preserves_partial_utf8_and_ignores_bad_lines() {
        let dir = tempfile::tempdir().unwrap();
        let (mut output, stdout) = WorkerOutput::create(dir.path().join("events.jsonl")).unwrap();
        drop(stdout);
        let mut writer = fs::OpenOptions::new()
            .append(true)
            .open(&output.path)
            .unwrap();
        writer
            .write_all(b"invalid\xff\n{\"type\":\"turn.started\"}\n{\"label\":\"")
            .unwrap();
        writer.write_all(&[0xc3]).unwrap();
        assert_eq!(
            output.events(false).unwrap(),
            vec![json!({"type":"turn.started"})]
        );
        writer.write_all(&[0xa9, b'"', b'}', b'\n']).unwrap();
        assert_eq!(output.events(false).unwrap(), vec![json!({"label":"é"})]);
        writer.write_all(b"{\"type\":\"turn.completed\"}").unwrap();
        assert!(output.events(false).unwrap().is_empty());
        assert_eq!(
            output.events(true).unwrap(),
            vec![json!({"type":"turn.completed"})]
        );
        assert!(output.events(true).unwrap().is_empty());
    }

    #[test]
    fn child_can_finish_after_progress_reader_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        let (output, stdout) = WorkerOutput::create(path.clone()).unwrap();
        let mut child = Command::new("python3")
            .args([
                "-c",
                "import sys; sys.stdout.write('x' * (4 * 1024 * 1024)); sys.stdout.flush()",
            ])
            .stdout(stdout)
            .spawn()
            .unwrap();
        drop(output);
        assert!(child.wait().unwrap().success());
        assert_eq!(fs::metadata(path).unwrap().len(), 4 * 1024 * 1024);
    }

    #[test]
    fn explicit_resume_retries_only_runner_failures_without_erasing_history() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path(), "retry-proof").unwrap();
        let sid = store
            .command(Action::Open {
                chat_id: "chat".into(),
                name: "Build".into(),
                goal: "Build the selected design".into(),
            })
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut ids = vec![];
        for label in ["runner failure", "design question", "finished"] {
            ids.push(
                store
                    .command(Action::AddGoalTask {
                        session_id: sid.clone(),
                        scope_of_change: label.into(),
                        description: label.into(),
                        system_refs: vec![],
                        depends_on: vec![],
                    })
                    .unwrap()["taskId"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            );
        }
        store
            .transaction(|state| {
                let tasks = &mut state.sessions.get_mut(&sid).unwrap().tasks;
                let failed = tasks.get_mut(&ids[0]).unwrap();
                failed.state = TaskState::Blocked;
                failed.blocker =
                    Some("native codex exited with exit status: 101; inspect worker logs".into());
                let question = tasks.get_mut(&ids[1]).unwrap();
                question.state = TaskState::Blocked;
                question.blocker =
                    Some("Which canonical Move schema should be implemented?".into());
                tasks.get_mut(&ids[2]).unwrap().state = TaskState::Complete;
                Ok(())
            })
            .unwrap();
        let saved = store.state.sessions[&sid].tasks.clone();
        store
            .command(Action::Execute {
                session_id: sid.clone(),
                running: true,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let mut manager = NativeBuilders::default();
        manager
            .sync(root.path(), Some("codex"), &mut store)
            .unwrap();
        assert_eq!(
            store.state.sessions[&sid].tasks[&ids[0]].state,
            TaskState::Pending
        );
        assert_eq!(
            store.state.sessions[&sid].tasks[&ids[1]].state,
            TaskState::Blocked
        );
        assert_eq!(
            store.state.sessions[&sid].tasks[&ids[2]].state,
            TaskState::Complete
        );
        for (id, before) in saved {
            let after = &store.state.sessions[&sid].tasks[&id];
            assert_eq!(before.generation, after.generation);
            assert_eq!(
                serde_json::to_value(before.evidence).unwrap(),
                serde_json::to_value(&after.evidence).unwrap()
            );
            assert_eq!(
                serde_json::to_value(before.attempts).unwrap(),
                serde_json::to_value(&after.attempts).unwrap()
            );
        }
        store
            .transaction(|state| {
                let task = state
                    .sessions
                    .get_mut(&sid)
                    .unwrap()
                    .tasks
                    .get_mut(&ids[0])
                    .unwrap();
                task.state = TaskState::Blocked;
                task.blocker = Some("Native runner failure: simulated output error".into());
                Ok(())
            })
            .unwrap();
        manager
            .sync(root.path(), Some("codex"), &mut store)
            .unwrap();
        assert_eq!(
            store.state.sessions[&sid].tasks[&ids[0]].state,
            TaskState::Blocked
        );
        store
            .command(Action::Execute {
                session_id: sid.clone(),
                running: true,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        manager
            .sync(root.path(), Some("codex"), &mut store)
            .unwrap();
        assert_eq!(
            store.state.sessions[&sid].tasks[&ids[0]].state,
            TaskState::Pending
        );
    }

    #[test]
    fn runner_failure_blocks_dependents_but_keeps_independent_evaluations_dispatchable() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path(), "failure-isolation").unwrap();
        let sid = store
            .command(Action::Open {
                chat_id: "chat".into(),
                name: "Build".into(),
                goal: "Evaluate published work".into(),
            })
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut ids: Vec<String> = vec![];
        for name in ["failed evaluation", "dependent", "independent evaluation"] {
            let dependencies = if name == "dependent" {
                vec![ids[0].clone()]
            } else {
                vec![]
            };
            let id = store
                .command(Action::AddGoalTask {
                    session_id: sid.clone(),
                    scope_of_change: name.into(),
                    description: name.into(),
                    system_refs: vec![],
                    depends_on: dependencies,
                })
                .unwrap()["taskId"]
                .as_str()
                .unwrap()
                .to_owned();
            ids.push(id);
        }
        store
            .command(Action::Execute {
                session_id: sid.clone(),
                running: true,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let mut manager = NativeBuilders::default();
        manager
            .sync(root.path(), Some("codex"), &mut store)
            .unwrap();
        store
            .transaction(|state| {
                let tasks = &mut state.sessions.get_mut(&sid).unwrap().tasks;
                tasks.get_mut(&ids[0]).unwrap().state = TaskState::Blocked;
                tasks.get_mut(&ids[0]).unwrap().blocker =
                    Some("Native runner failure: simulated".into());
                tasks.get_mut(&ids[2]).unwrap().purpose = "evaluate".into();
                Ok(())
            })
            .unwrap();
        manager
            .sync(root.path(), Some("codex"), &mut store)
            .unwrap();
        assert!(native_dispatch_ready(
            &store.state,
            &store.state.sessions[&sid]
        ));
        store
            .command(Action::RegisterWorker {
                worker_id: "ssw-native-independent".into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        let claim = store
            .command(Action::Claim {
                session_id: sid.clone(),
                worker_id: "ssw-native-independent".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        assert_eq!(claim["task"]["id"], ids[2]);
        assert_eq!(
            store.state.sessions[&sid].tasks[&ids[0]].state,
            TaskState::Blocked
        );
        assert_eq!(
            store.state.sessions[&sid].tasks[&ids[1]].state,
            TaskState::Pending
        );
        assert!(!native_selected_work_ready(
            &store.state,
            &store.state.sessions[&sid]
        ));
    }

    #[test]
    fn completed_native_receipt_is_ingested_once_after_manager_restart() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path(), "receipt-restart").unwrap();
        let session = store
            .command(Action::Open {
                chat_id: "chat".into(),
                name: "Build".into(),
                goal: "Finish the selected implementation".into(),
            })
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        let task_id = store
            .command(Action::AddGoalTask {
                session_id: session.clone(),
                scope_of_change: "finish publisher".into(),
                description: "Finish publisher".into(),
                system_refs: vec![],
                depends_on: vec![],
            })
            .unwrap()["taskId"]
            .as_str()
            .unwrap()
            .to_owned();
        store
            .command(Action::Execute {
                session_id: session.clone(),
                running: true,
                task_id: Some(task_id.clone()),
                scope_ref: None,
            })
            .unwrap();
        let worker_id = "ssw-native-restart-proof";
        store
            .command(Action::RegisterWorker {
                worker_id: worker_id.into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        let claim = store
            .command(Action::Claim {
                session_id: session.clone(),
                worker_id: worker_id.into(),
                task_id: Some(task_id.clone()),
                scope_ref: None,
            })
            .unwrap();
        let attempt_id = claim["task"]["attempt"]["id"].as_str().unwrap().to_owned();
        store
            .command(Action::Activity {
                session_id: session.clone(),
                task_id: task_id.clone(),
                attempt_id,
                phase: "checking".into(),
                message: "Checks passed".into(),
            })
            .unwrap();
        let directory = root.path().join(".ss/run/build-workers");
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join(format!("{worker_id}.result.json")),
            serde_json::to_vec(&json!({
                "outcome":"complete",
                "summary":"Publisher completed before the manager restarted.",
                "checks":["focused publisher test passed"],
                "changedPaths":["src/publisher.rs"],
                "question":null,
                "decisions":[],
                "additions":[]
            }))
            .unwrap(),
        )
        .unwrap();

        let mut restarted = NativeBuilders::default();
        restarted.sync(root.path(), None, &mut store).unwrap();
        let task = &store.state.sessions[&session].tasks[&task_id];
        assert_eq!(task.state, TaskState::Complete);
        assert_eq!(task.evidence.len(), 1);
        assert_eq!(task.attempts.len(), 1);
        assert!(task.attempts[0].acknowledged);
        assert!(task.attempts[0].stop_acknowledged);

        restarted.sync(root.path(), None, &mut store).unwrap();
        let task = &store.state.sessions[&session].tasks[&task_id];
        assert_eq!(task.evidence.len(), 1);
        assert_eq!(task.attempts.len(), 1);
    }

    #[test]
    fn malformed_recovered_receipt_does_not_stop_other_work_or_repeat() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path(), "bad-receipt").unwrap();
        let sid = store
            .command(Action::Open {
                chat_id: "chat".into(),
                name: "Build".into(),
                goal: "Build independent tasks".into(),
            })
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut ids = vec![];
        for name in ["bad receipt", "independent"] {
            ids.push(
                store
                    .command(Action::AddGoalTask {
                        session_id: sid.clone(),
                        scope_of_change: name.into(),
                        description: name.into(),
                        system_refs: vec![],
                        depends_on: vec![],
                    })
                    .unwrap()["taskId"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            );
        }
        store
            .command(Action::Execute {
                session_id: sid.clone(),
                running: true,
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let mut manager = NativeBuilders::default();
        manager.sync(root.path(), None, &mut store).unwrap();
        let worker = "ssw-native-bad-receipt";
        store
            .command(Action::RegisterWorker {
                worker_id: worker.into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        let claim = store
            .command(Action::Claim {
                session_id: sid.clone(),
                worker_id: worker.into(),
                task_id: Some(ids[0].clone()),
                scope_ref: None,
            })
            .unwrap();
        store
            .command(Action::Activity {
                session_id: sid.clone(),
                task_id: ids[0].clone(),
                attempt_id: claim["task"]["attempt"]["id"].as_str().unwrap().into(),
                phase: "evaluating".into(),
                message: "Evaluating".into(),
            })
            .unwrap();
        let directory = root.path().join(".ss/run/build-workers");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(format!("{worker}.result.json")), "{invalid").unwrap();
        for _ in 0..2 {
            manager
                .sync(root.path(), Some("codex"), &mut store)
                .unwrap();
            let failed = &store.state.sessions[&sid].tasks[&ids[0]];
            assert_eq!(failed.state, TaskState::Blocked);
            assert_eq!(failed.attempts.len(), 1);
            assert!(
                failed
                    .blocker
                    .as_ref()
                    .unwrap()
                    .contains("receipt recovery")
            );
            assert!(native_dispatch_ready(
                &store.state,
                &store.state.sessions[&sid]
            ));
        }
    }

    #[test]
    #[ignore = "read-only audit of explicitly supplied live and backup workflow snapshots"]
    fn preserved_workflow_tasks_and_evidence_survive_runner_update() {
        let before = crate::workflow_graph::load_live(Path::new(
            &std::env::var("SSW_PRESERVED_BASELINE").expect("SSW_PRESERVED_BASELINE"),
        ))
        .unwrap()
        .unwrap();
        let after = crate::workflow_graph::load_live(Path::new(
            &std::env::var("SSW_PRESERVED_CURRENT").expect("SSW_PRESERVED_CURRENT"),
        ))
        .unwrap()
        .unwrap();
        assert_eq!(before.project_id, after.project_id);
        for (sid, session) in &before.sessions {
            let current = &after.sessions[sid];
            for goal in &session.goals {
                assert!(
                    current.goals.iter().any(|g| g.id == goal.id),
                    "lost goal {}",
                    goal.id
                );
            }
            for question in session.questions.keys() {
                assert!(
                    current.questions.contains_key(question),
                    "lost question {question}"
                );
            }
            let mut evidence = 0;
            for (tid, task) in &session.tasks {
                let preserved = &current.tasks[tid];
                assert_eq!(
                    serde_json::to_value(&task.attempts).unwrap(),
                    serde_json::to_value(&preserved.attempts[..task.attempts.len()]).unwrap(),
                    "lost attempt history for {tid}"
                );
                assert_eq!(
                    serde_json::to_value(&task.evidence).unwrap(),
                    serde_json::to_value(&preserved.evidence[..task.evidence.len()]).unwrap(),
                    "lost evidence for {tid}"
                );
                if task.state == TaskState::Complete {
                    assert_eq!(
                        preserved.state,
                        TaskState::Complete,
                        "lost completion for {tid}"
                    );
                }
                evidence += task.evidence.len();
            }
            println!(
                "Preserved {}: {} existing tasks, {} completed, {} evidence records; chat {}",
                session.name,
                session.tasks.len(),
                session
                    .tasks
                    .values()
                    .filter(|t| t.state == TaskState::Complete)
                    .count(),
                evidence,
                session.chat_id
            );
        }
    }

    // Uses the actual installed CLI, model, normal workspace sandbox, structured
    // result parser, and durable queue. Opt in explicitly; no sponsor state used.
    #[test]
    #[ignore = "requires an authenticated native Codex CLI and model access"]
    fn real_codex_worker_codes_checks_and_returns_durable_result() {
        let root =
            PathBuf::from(std::env::var("SSW_NATIVE_PROOF_DIR").expect("SSW_NATIVE_PROOF_DIR"));
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("arithmetic.py"),
            "def add(a, b):\n    return a - b\n",
        )
        .unwrap();
        fs::write(root.join("test_arithmetic.py"), "import unittest\nfrom arithmetic import add\nclass AdditionTests(unittest.TestCase):\n    def test_positive(self): self.assertEqual(add(2, 3), 5)\n    def test_negative(self): self.assertEqual(add(-2, 3), 1)\n    def test_zero(self): self.assertEqual(add(0, 0), 0)\n").unwrap();
        assert!(
            !Command::new("python3")
                .args(["-m", "unittest", "-v"])
                .current_dir(&root)
                .output()
                .unwrap()
                .status
                .success()
        );
        let mut store = Store::open(&root, "native-runner-proof").unwrap();
        let sid = store
            .command(Action::Open {
                chat_id: "isolated-proof".into(),
                name: "Native runner proof".into(),
                goal: "Fix addition and prove the native runner records its real code/test result"
                    .into(),
            })
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        let tid = store.command(Action::AddGoalTask { session_id: sid.clone(), scope_of_change: "fix addition".into(), description: "Fix ONLY arithmetic.py so add(a,b) returns a+b. Do not modify test_arithmetic.py. Run python3 -m unittest -v, ensure all 3 tests pass, and return complete with that actual check and changedPaths [arithmetic.py]. No other functionality or files.".into(), system_refs: vec![], depends_on: vec![] }).unwrap()["taskId"].as_str().unwrap().to_owned();
        store
            .command(Action::RegisterWorker {
                worker_id: "proof-worker".into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        let context = store
            .command(Action::Claim {
                session_id: sid.clone(),
                worker_id: "proof-worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let schema = root.join("result.schema.json");
        fs::write(
            &schema,
            serde_json::to_vec_pretty(&result_schema()).unwrap(),
        )
        .unwrap();
        let result_path = root.join("result.json");
        let (output, stdout) = WorkerOutput::create(root.join("stdout.jsonl")).unwrap();
        let mut command = worker_command("codex", &root, &context, &schema, &result_path);
        command
            .stdout(stdout)
            .stderr(fs::File::create(root.join("stderr.log")).unwrap());
        let child = command.spawn().unwrap();
        let mut job = Job {
            child,
            worker_id: "proof-worker".into(),
            provider: "codex".into(),
            task_id: tid.clone(),
            attempt_id: context["task"]["attempt"]["id"].as_str().unwrap().into(),
            result_path,
            output,
            phase: "dispatched".into(),
            context,
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
        let mut saw_edit = false;
        loop {
            for event in job.output.events(false).unwrap() {
                if event["type"] == "turn.started" {
                    activity(&mut store, &sid, &job, "evaluating").unwrap();
                }
                if event["item"]["type"] == "file_change" {
                    saw_edit = true;
                    activity(&mut store, &sid, &job, "authoring").unwrap();
                }
            }
            if let Some(status) = job.child.try_wait().unwrap() {
                assert!(
                    status.success(),
                    "native worker failed; inspect {}",
                    root.display()
                );
                break;
            }
            if std::time::Instant::now() > deadline {
                stop(&mut job);
                panic!("native proof timed out; inspect {}", root.display());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        job.output.events(true).unwrap();
        finish(&mut store, &sid, &job).unwrap();
        assert!(saw_edit, "missing native file-change event");
        assert!(
            Command::new("python3")
                .args(["-m", "unittest", "-v"])
                .current_dir(&root)
                .output()
                .unwrap()
                .status
                .success()
        );
        let reopened = Store::open(&root, "native-runner-proof").unwrap();
        let task = &reopened.state.sessions[&sid].tasks[&tid];
        assert_eq!(task.state, TaskState::Complete);
        assert_eq!(task.evidence.len(), 1);
        assert_eq!(task.evidence[0].changed_paths, vec!["arithmetic.py"]);
        assert!(!task.evidence[0].checks.is_empty());
        assert!(
            !fs::read_to_string(root.join("stderr.log"))
                .unwrap()
                .contains("Broken pipe")
        );
        println!("Native coding proof passed: {}", root.display());
    }
    #[test]
    fn evaluation_assessment_adds_missing_code_without_a_separate_test_gate() {
        use crate::live_sessions::{NodeInput, NodeStatus};
        let directory = tempfile::tempdir().unwrap();
        let mut store = Store::open(directory.path(), "project").unwrap();
        let node = NodeInput {
            id: "node".into(),
            label: "Greeting".into(),
            element_type: "bpmn:Task".into(),
            evaluation_eligible: true,
            diagram: "main.bpmn".into(),
            diagram_revision: "v1".into(),
            source_id: "Greeting".into(),
            markdown: "Return hello".into(),
            fingerprint: "v1".into(),
            status: NodeStatus::Open,
            linked_context: vec![],
        };
        let scopes = BTreeMap::from([("node".into(), vec!["node".into()])]);
        store.reconcile(vec![node.clone()], &scopes).unwrap();
        let session = store
            .command(Action::Start {
                chat_id: "chat".into(),
                name: "Greeting".into(),
                scope_ref: "node".into(),
            })
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        store.reconcile(vec![node], &scopes).unwrap();
        store
            .command(Action::RegisterWorker {
                worker_id: "worker".into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        let context = store
            .command(Action::Claim {
                session_id: session.clone(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let result_path = directory.path().join("result.json");
        fs::write(&result_path,serde_json::to_vec(&json!({"outcome":"evaluated","summary":"Inspected source: the greeting function is absent", "checks":[], "changedPaths":[],"question":null,"decisions":[],"additions":[{"scopeOfChange":"return hello","description":"Implement greeting() returning hello","dependsOn":[]}]})).unwrap()).unwrap();
        let mut job = Job {
            child: Command::new("true").spawn().unwrap(),
            worker_id: "worker".into(),
            provider: "codex".into(),
            task_id: context["task"]["id"].as_str().unwrap().into(),
            attempt_id: context["task"]["attempt"]["id"].as_str().unwrap().into(),
            result_path,
            output: WorkerOutput::create(directory.path().join("stdout.jsonl"))
                .unwrap()
                .0,
            phase: "evaluating".into(),
            context,
        };
        finish(&mut store, &session, &job).unwrap();
        job.child.wait().unwrap();
        assert_eq!(
            store.state.sessions[&session].tasks[&job.task_id].state,
            TaskState::Complete
        );
        assert!(
            store.state.sessions[&session]
                .tasks
                .values()
                .any(|t| t.purpose == "implement" && t.state == TaskState::Pending)
        );
        assert_eq!(store.state.nodes["node"].status, NodeStatus::Open);
    }
    #[test]
    fn evaluation_receipt_resolves_dependencies_between_new_scopes_once() {
        use crate::live_sessions::{NodeInput, NodeStatus};
        let directory = tempfile::tempdir().unwrap();
        let mut store = Store::open(directory.path(), "evaluation-receipt").unwrap();
        let node = NodeInput {
            id: "controller".into(),
            label: "memoryd:controller".into(),
            element_type: "bpmn:Participant".into(),
            evaluation_eligible: true,
            diagram: "memoryd/main.bpmn".into(),
            diagram_revision: "v1".into(),
            source_id: "Controller".into(),
            markdown: "Reconcile the canonical listing at startup".into(),
            fingerprint: "v1".into(),
            status: NodeStatus::Open,
            linked_context: vec![],
        };
        let scopes = BTreeMap::from([("controller".into(), vec!["controller".into()])]);
        store.reconcile(vec![node.clone()], &scopes).unwrap();
        let session = store
            .command(Action::Start {
                chat_id: "chat".into(),
                name: "Publisher evaluation".into(),
                scope_ref: "controller".into(),
            })
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        store.reconcile(vec![node], &scopes).unwrap();
        store
            .command(Action::RegisterWorker {
                worker_id: "worker".into(),
                provider: "codex".into(),
                capacity: 1,
                remote: false,
            })
            .unwrap();
        let context = store
            .command(Action::Claim {
                session_id: session.clone(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .unwrap();
        let task_id = context["task"]["id"].as_str().unwrap().to_string();
        let result_path = directory.path().join("result.json");
        fs::write(
            &result_path,
            serde_json::to_vec(&json!({
                "outcome":"evaluated",
                "summary":"Source review found three ordered changes.",
                "checks":["Source inspection only"],
                "changedPaths":[],
                "question":null,
                "decisions":[],
                "additions":[
                    {"scopeOfChange":"object-only publication","description":"Use typed listings.","dependsOn":[]},
                    {"scopeOfChange":"startup reconciliation","description":"Reconcile at startup.","dependsOn":["object-only publication"]},
                    {"scopeOfChange":"deployment configuration","description":"Update configuration.","dependsOn":["startup reconciliation"]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut job = Job {
            child: Command::new("true").spawn().unwrap(),
            worker_id: "worker".into(),
            provider: "codex".into(),
            task_id: task_id.clone(),
            attempt_id: context["task"]["attempt"]["id"].as_str().unwrap().into(),
            result_path,
            output: WorkerOutput::create(directory.path().join("stdout.jsonl"))
                .unwrap()
                .0,
            phase: "evaluating".into(),
            context,
        };
        finish(&mut store, &session, &job).unwrap();
        job.child.wait().unwrap();
        let evaluation = &store.state.sessions[&session].tasks[&task_id];
        assert_eq!(evaluation.state, TaskState::Complete);
        assert_eq!(evaluation.evidence.len(), 1);
        assert_eq!(evaluation.attempts.len(), 1);
        assert!(evaluation.attempts[0].acknowledged);
        assert!(evaluation.attempts[0].stop_acknowledged);
        let tasks = &store.state.sessions[&session].tasks;
        let first = tasks
            .values()
            .find(|task| task.scope_of_change == "object-only publication")
            .unwrap();
        let second = tasks
            .values()
            .find(|task| task.scope_of_change == "startup reconciliation")
            .unwrap();
        let third = tasks
            .values()
            .find(|task| task.scope_of_change == "deployment configuration")
            .unwrap();
        assert_eq!(second.depends_on, vec![first.id.clone()]);
        assert_eq!(third.depends_on, vec![second.id.clone()]);
    }
    #[test]
    fn native_commands_use_low_thinking_and_keep_normal_workspace_permissions() {
        let context = json!({"task":{"purpose":"goal"}});
        let command = worker_command(
            "codex",
            Path::new("/tmp/project"),
            &context,
            Path::new("/tmp/schema"),
            Path::new("/tmp/result"),
        );
        let args: Vec<_> = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"model_reasoning_effort=\"low\"".into()));
        assert!(args.contains(&"workspace-write".into()));
        assert!(args.contains(&"--output-schema".into()));
        assert!(!args.iter().any(|a| a.contains("bypass")));
        let context = json!({"task":{"purpose":"evaluate"}});
        let command = worker_command(
            "codex",
            Path::new("/tmp/project"),
            &context,
            Path::new("/tmp/schema"),
            Path::new("/tmp/result"),
        );
        assert!(command.get_args().any(|a| a == "read-only"));
    }
}
