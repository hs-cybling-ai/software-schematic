use crate::{
    AppState, Error, Result, assistant, magic_groups,
    magic_session::{MAX_QUESTIONS, Scope, Session, Store},
    project_runtime::ProjectRuntime,
    resolved_assistant_provider,
};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/assistant/magic", get(list).post(open))
        .route("/api/assistant/magic/notes", post(export_scope))
        .route("/api/assistant/magic/reset", post(reset_scope))
        .route(
            "/api/assistant/magic/{id}",
            get(load).put(update).delete(delete),
        )
        .route("/api/assistant/magic/{id}/generate", post(generate))
        .route("/api/assistant/magic/{id}/export", get(export))
        .layer(DefaultBodyLimit::max(512 * 1024))
}
fn auth(runtime: Option<Extension<ProjectRuntime>>, q: &BTreeMap<String, String>) -> Result<()> {
    if let Some(Extension(r)) = runtime {
        r.authenticate(
            q.get("token").map(String::as_str).unwrap_or(""),
            q.get("projectId").map(String::as_str).unwrap_or(""),
            q.get("generation").map(String::as_str).unwrap_or(""),
        )?;
    }
    Ok(())
}
fn lock(state: &AppState) -> Result<std::sync::MutexGuard<'_, ()>> {
    state
        .magic_lock
        .lock()
        .map_err(|_| Error::Message("Design storage is busy; retry".into()))
}
async fn open(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Json(scope): Json<Scope>,
) -> Result<Json<Session>> {
    auth(runtime, &q)?;
    let _lock = lock(&state)?;
    Ok(Json(Store::new(&state.project)?.open(scope)?))
}
async fn list(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
) -> Result<Json<Vec<Value>>> {
    auth(runtime, &q)?;
    let _lock = lock(&state)?;
    Ok(Json(Store::new(&state.project)?.list()?))
}
async fn load(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Path(id): Path<String>,
) -> Result<Json<Session>> {
    auth(runtime, &q)?;
    let _lock = lock(&state)?;
    Ok(Json(Store::new(&state.project)?.load(&id)?))
}
async fn export(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Path(id): Path<String>,
) -> Result<String> {
    auth(runtime, &q)?;
    let _lock = lock(&state)?;
    Ok(Store::new(&state.project)?.export(&id)?)
}
async fn delete(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    auth(runtime, &q)?;
    let _lock = lock(&state)?;
    Store::new(&state.project)?.delete(&id)?;
    Ok(Json(json!({"deleted":true})))
}

async fn export_scope(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Json(scope): Json<Scope>,
) -> Result<String> {
    auth(runtime, &q)?;
    scope.validate()?;
    let _lock = lock(&state)?;
    let store = Store::new(&state.project)?;
    store.export(&store.id(&scope))
}
async fn reset_scope(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Json(scope): Json<Scope>,
) -> Result<Json<Session>> {
    auth(runtime, &q)?;
    scope.validate()?;
    let _lock = lock(&state)?;
    let store = Store::new(&state.project)?;
    let id = store.id(&scope);
    if store.load(&id).is_ok() || state.project.join(".ss/workflows/magic").join(&id).exists() {
        store.delete(&id)?;
    }
    Ok(Json(store.open(scope)?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Update {
    checkpoint: u64,
    request_id: String,
    action: String,
    text: Option<String>,
    outcomes: Option<Vec<Value>>,
    proposal: Option<assistant::AssistantPlan>,
    recovery: Option<Value>,
}
async fn update(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Path(id): Path<String>,
    Json(input): Json<Update>,
) -> Result<Json<Session>> {
    auth(runtime, &q)?;
    let _lock = lock(&state)?;
    let store = Store::new(&state.project)?;
    let mut s = store.load(&id)?;
    if s.last_request_id.as_deref() == Some(&input.request_id) {
        return Ok(Json(s));
    }
    if s.checkpoint != input.checkpoint {
        return Err(Error::Message("This object’s design changed in another window; reopen magic to resume its latest checkpoint".into()));
    }
    if input.request_id.is_empty() || input.request_id.len() > 128 {
        return Err(Error::Message("Invalid checkpoint request".into()));
    }
    match input.action.as_str() {
        "draft" => {
            let text = input.text.unwrap_or_default();
            if text.len() > 16 * 1024 {
                return Err(Error::Message(
                    "Draft input exceeds its limit; export it first".into(),
                ));
            }
            s.draft_input = text;
        }
        "answer" => {
            let text = input.text.unwrap_or_default();
            let count = s.turns.len();
            let total: usize = s.turns.iter().map(|t| t.text.len()).sum();
            if text.trim().is_empty()
                || text.len() > 16 * 1024
                || count + 3 > assistant::MAX_TURNS
                || total + text.len() > 128 * 1024
            {
                return Err(Error::Message(
                    "Design input is empty or full; export notes before starting fresh".into(),
                ));
            }
            s.draft_input.clear();
            s.turns.push(assistant::AssistantTurn {
                role: assistant::AssistantTurnRole::User,
                text,
            });
            s.proposal = None;
            s.phase = "interview".into();
            s.diagnostics.clear();
        }
        "suspend" => {
            if s.phase != "applied" && s.recovery.is_none() {
                s.phase = "suspended".into();
            }
        }
        "continue" => {
            if let Some(plan) = s.proposal.take() {
                let summary = plan.summary;
                s.turns.push(assistant::AssistantTurn {
                    role: assistant::AssistantTurnRole::ProposalSummary,
                    text: summary,
                });
            }
            s.phase = "interview".into();
        }
        "apply" => {
            if s.phase != "preview" || s.proposal.is_none() {
                return Err(Error::Message(
                    "Drawing is no longer approvable; regenerate it".into(),
                ));
            }
            s.phase = "applying".into();
            s.apply_outcomes.clear();
        }
        "before" => {
            if s.phase != "applying" {
                return Err(Error::Message("No drawing application is active".into()));
            }
            s.recovery = input.recovery;
        }
        "progress" => {
            if s.phase != "applying" {
                return Err(Error::Message("No drawing application is active".into()));
            }
            s.apply_outcomes = input.outcomes.unwrap_or_default();
            s.recovery = None;
        }
        "recovered" => {
            s.recovery = None;
            s.proposal = None;
            s.phase = "recoverableError".into();
            s.diagnostics = vec![
                json!({"message":"Interrupted group restored; retry drawing from current context"}),
            ];
        }
        "outcome" => {
            if s.phase != "applying" {
                return Err(Error::Message("No drawing application is active".into()));
            }
            let outcomes = input.outcomes.unwrap_or_default();
            if serde_json::to_vec(&outcomes).unwrap_or_default().len() > 64 * 1024 {
                return Err(Error::Message("Drawing outcome exceeds limit".into()));
            }
            s.apply_outcomes = outcomes;
            s.phase = "applied".into();
            s.proposal = None;
            s.recovery = None;
        }
        "failed" => {
            s.phase = "recoverableError".into();
            s.proposal = None;
            s.diagnostics = vec![
                json!({"message":input.text.unwrap_or_else(||"Drawing could not finish; retry from the saved design".into())}),
            ];
        }
        "preview" => {
            let plan = input
                .proposal
                .ok_or_else(|| Error::Message("Missing preview".into()))?;
            if s.proposal.as_ref().is_none_or(|saved| {
                saved.request_id != plan.request_id
                    || saved.source_revision != plan.source_revision
                    || saved.version != plan.version
                    || plan
                        .operations
                        .iter()
                        .any(|op| !saved.operations.contains(op))
            }) {
                return Err(Error::Message("Preview has changed; retry drawing".into()));
            }
            s.proposal = Some(plan);
        }
        _ => return Err(Error::Message("Unknown magic checkpoint action".into())),
    }
    s.last_request_id = Some(input.request_id);
    s.checkpoint += 1;
    store.save(&s)?;
    Ok(Json(s))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Generate {
    checkpoint: u64,
    request_id: String,
    snapshot: Value,
    draw: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Interview {
    ready: bool,
    question: Option<String>,
    summary: String,
}
fn parse_interview(reply: &str) -> Option<Interview> {
    let clean = reply
        .trim()
        .strip_prefix("```json")
        .or_else(|| reply.trim().strip_prefix("```"))
        .unwrap_or(reply.trim())
        .trim()
        .trim_end_matches("```")
        .trim();
    let value: Interview = serde_json::from_str(clean).ok()?;
    if value.summary.len() > 8 * 1024 || value.summary.contains('?') {
        return None;
    }
    if let Some(q) = &value.question {
        if value.ready
            || q.trim().is_empty()
            || q.len() > 800
            || q.matches('?').count() > 1
            || q.contains('\n')
            || q.contains(';')
            || q.contains(',')
            || q.contains(" and ")
            || q.contains(" or ")
        {
            return None;
        }
    } else if !value.ready && value.summary.trim().is_empty() {
        return None;
    }
    Some(value)
}
async fn generate(
    State(state): State<AppState>,
    runtime: Option<Extension<ProjectRuntime>>,
    Query(q): Query<BTreeMap<String, String>>,
    Path(id): Path<String>,
    Json(input): Json<Generate>,
) -> Result<Json<Session>> {
    auth(runtime, &q)?;
    let _permit = state
        .assistant_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::Message("Assistant is busy; retry drawing shortly".into()))?;
    let mut s = {
        let _lock = lock(&state)?;
        let store = Store::new(&state.project)?;
        let mut s = store.load(&id)?;
        if s.last_request_id.as_deref() == Some(&input.request_id) {
            return Ok(Json(s));
        }
        if s.checkpoint != input.checkpoint || !s.scope.matches_snapshot(&input.snapshot) {
            return Err(Error::Message(
                "Magic scope or checkpoint changed; reopen this object’s magic button".into(),
            ));
        }
        if s.turns.is_empty() {
            return Err(Error::Message("Describe the intended design first".into()));
        }
        s.source_revision = input.snapshot["sourceRevision"]
            .as_str()
            .unwrap_or_default()
            .into();
        s.proposal = None;
        s.last_request_id = Some(input.request_id.clone());
        s.checkpoint += 1;
        s.phase = "generating".into();
        store.save(&s)?;
        s
    };
    let reservation = s.checkpoint;
    let provider = resolved_assistant_provider(&state.project);
    let work = async {
        if !input.draw && s.question_count < MAX_QUESTIONS {
            let mut snapshot = input.snapshot.clone();
            snapshot["magicInterview"] = json!({"questionCount":s.question_count});
            let request = assistant::AssistantConversationRequest {
                request_id: input.request_id.clone(),
                snapshot,
                turns: s.turns.clone(),
            };
            let mut parsed = None;
            for _ in 0..2 {
                let result = tokio::time::timeout(
                    Duration::from_secs(30),
                    assistant::converse(&request, state.project.as_ref().clone(), provider.clone()),
                )
                .await
                .map_err(|_| {
                    Error::Message("Assistant timed out; your design is saved".into())
                })??;
                if let Some(response) = parse_interview(&result.reply) {
                    parsed = Some(response);
                    break;
                }
            }
            if let Some(interview) = parsed {
                if !interview.summary.trim().is_empty() {
                    s.turns.push(assistant::AssistantTurn {
                        role: assistant::AssistantTurnRole::Assistant,
                        text: interview.summary,
                    });
                }
                if let Some(question) = interview.question {
                    s.question_count += 1;
                    s.turns.push(assistant::AssistantTurn {
                        role: assistant::AssistantTurnRole::Assistant,
                        text: question,
                    });
                    s.phase = "interview".into();
                    return Ok::<(), Error>(());
                }
                if !interview.ready {
                    s.phase = "interview".into();
                    return Ok(());
                }
            }
        }
        let mut generation_snapshot = input.snapshot;
        generation_snapshot["magicGeneration"] = json!(true);
        let completeness = if s.turns.iter().any(|turn| {
            matches!(turn.role, assistant::AssistantTurnRole::User) && {
                let text = turn.text.to_ascii_lowercase();
                text.contains("complete process")
                    || text.contains("end-to-end")
                    || text.contains("full process")
            }
        }) {
            "This is an explicitly requested complete end-to-end process; include valid triggers, outcomes and connected activities."
        } else {
            "This may be a partial refinement; do not require artificial start events."
        };
        let request = assistant::AssistantRequest {
            request_id: input.request_id.clone(),
            prompt: format!(
                "Draw useful valid diagram changes from the saved design; document remaining assumptions and unresolved details. Iterate on the CURRENT diagram and ownedDiagrams, reuse existing IDs and Names, and do not recreate successfully applied objects. Prior application outcomes: {}. {}",
                serde_json::to_string(&s.apply_outcomes).unwrap_or_default(),
                completeness
            ),
            snapshot: generation_snapshot,
            turns: s.turns.clone(),
        };
        // Save documentation from both the initial and repaired candidates, even when the drawing is invalid.
        let outcome = assistant::generate_captured_outcome(
            &request,
            state.project.as_ref().clone(),
            provider,
            |plan| {
                let _lock = lock(&state)?;
                let store = Store::new(&state.project)?;
                let mut current = store.load(&id)?;
                if current.checkpoint != reservation {
                    return Err(Error::Message(
                        "Drawing was cancelled; design is saved".into(),
                    ));
                }
                current.capture_drafts(plan);
                store.save(&current)?;
                s.capture_drafts(plan);
                Ok(())
            },
        )
        .await?;
        match outcome {
            assistant::AssistantGenerationOutcome::Valid(result) => {
                s.proposal = Some(result.proposal);
                s.phase = "preview".into();
                s.diagnostics.clear();
            }
            assistant::AssistantGenerationOutcome::Invalid {
                candidate,
                diagnostics,
            } => {
                s.diagnostics = diagnostics
                    .iter()
                    .map(|d| serde_json::to_value(d).unwrap())
                    .collect();
                s.capture_drafts(&candidate.proposal);
                s.proposal = magic_groups::valid_subset(&candidate.proposal, &request);
                s.phase = if s.proposal.is_some() {
                    "preview"
                } else {
                    "recoverableError"
                }
                .into();
            }
        }
        Ok(())
    };
    let result = tokio::time::timeout(Duration::from_secs(125), work).await;
    if let Err(error) = result.unwrap_or_else(|_| {
        Err(Error::Message(
            "Drawing timed out; retry from the saved design".into(),
        ))
    }) {
        s.phase = "recoverableError".into();
        s.diagnostics = vec![json!({"message":error.to_string()})];
    }
    let _lock = lock(&state)?;
    let store = Store::new(&state.project)?;
    let current = store.load(&id)?;
    if current.checkpoint != reservation {
        return Ok(Json(current));
    }
    s.checkpoint += 1;
    store.save(&s)?;
    Ok(Json(s))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structured_questions_cannot_bundle_or_exceed_limits() {
        assert!(
            parse_interview(
                r#"{"ready":false,"question":"Who starts it? What happens next?","summary":""}"#
            )
            .is_none()
        );
        assert!(
            parse_interview(r#"{"ready":false,"question":"Who starts it?","summary":""}"#)
                .is_some()
        );
        assert!(
            parse_interview(r#"{"ready":true,"question":"Another question?","summary":""}"#)
                .is_none()
        );
    }
}
