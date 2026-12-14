//! Accepted blocker answers are part of their node's published contract.
use super::ProjectRuntime;
use crate::{
    Error, Result,
    live_design::{DesignChange, DesignRequest},
    live_sessions::{AnswerPublication, Command, LiveState, Question, TaskState},
};
use std::collections::BTreeMap;

fn target(state: &LiveState, session: &str, question: &Question) -> Option<String> {
    question.node_ref.clone().or_else(|| {
        state.sessions[session]
            .tasks
            .get(&question.task_id)
            .and_then(|t| t.node_ref.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn fixture() -> (tempfile::TempDir, ProjectRuntime, String, String, String) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ss")).unwrap();
        std::fs::create_dir_all(dir.path().join("schematics/shop/Order/docs")).unwrap();
        std::fs::write(dir.path().join(".ss/project-id"), "answers").unwrap();
        std::fs::write(dir.path().join("schematics/main.cmmn"), r#"<cmmn:definitions xmlns:cmmn="x" xmlns:ssw="y" id="Root" ssw:packageName="shop"><cmmn:processTask id="OrderDefinition" ssw:architecturalName="shop.Order"/><cmmn:planItem id="Order" definitionRef="OrderDefinition"/></cmmn:definitions>"#).unwrap();
        std::fs::write(dir.path().join("schematics/shop/Order/main.bpmn"), r#"<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:ssw="https://software-schematic.dev/schema/bpmn" id="Defs" ssw:processName="shop.Order" ssw:lifecycleVersion="live-1"><bpmn:process id="Process"><bpmn:task id="A" name="Read value" ssw:implementationStatus="open"/></bpmn:process></bpmn:definitions>"#).unwrap();
        std::fs::write(
            dir.path().join("schematics/shop/Order/docs/A.md"),
            "Preserve the existing contract.\n",
        )
        .unwrap();
        let runtime = ProjectRuntime::load(
            dir.path(),
            crate::schematic_graph::LoadOptions::deterministic_test(),
        )
        .unwrap();
        runtime
            .graph
            .attach_workflow(std::sync::Arc::new(runtime.clone()))
            .await;
        let node = runtime
            .live_state()
            .await
            .unwrap()
            .nodes
            .values()
            .find(|n| n.input.source_id == "A")
            .unwrap()
            .input
            .id
            .clone();
        let session = runtime
            .live_command(Command::Start {
                chat_id: "controller".into(),
                name: "Read value".into(),
                scope_ref: node.clone(),
            })
            .await
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        runtime
            .live_command(Command::RegisterWorker {
                worker_id: "worker".into(),
                provider: "local".into(),
                capacity: 32,
                remote: false,
            })
            .await
            .unwrap();
        let context = runtime
            .live_command(Command::Claim {
                session_id: session.clone(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .await
            .unwrap();
        let task = context["task"]["id"].as_str().unwrap().to_string();
        let attempt = context["task"]["attempt"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        runtime
            .live_command(Command::Activity {
                session_id: session.clone(),
                task_id: task.clone(),
                attempt_id: attempt.clone(),
                phase: "evaluating".into(),
                message: "Reading contract".into(),
            })
            .await
            .unwrap();
        let question = runtime
            .live_command(Command::Ask {
                session_id: session.clone(),
                task_id: task,
                attempt_id: attempt,
                question: "Which value should be returned?".into(),
            })
            .await
            .unwrap()["questionId"]
            .as_str()
            .unwrap()
            .to_string();
        (dir, runtime, session, question, node)
    }

    #[tokio::test]
    async fn answers_append_verified_node_documentation_once_and_reach_future_controllers() {
        let (_dir, runtime, session, question, node) = fixture().await;
        let command = || Command::Answer {
            session_id: session.clone(),
            question_id: question.clone(),
            answer: "Return the configured value unchanged.".into(),
        };
        let response = runtime.live_command(command()).await.unwrap();
        assert_eq!(response["documentationPublished"], true);
        runtime.live_command(command()).await.unwrap();
        let state = runtime.live_state().await.unwrap();
        let markdown = &state.nodes[&node].input.markdown;
        assert!(markdown.contains("Preserve the existing contract."));
        assert!(markdown.contains("Which value should be returned?"));
        assert_eq!(
            markdown
                .matches("Return the configured value unchanged.")
                .count(),
            1
        );
        assert!(state.sessions[&session].answer_publications[&question].verified());
        let another = runtime
            .live_command(Command::Start {
                chat_id: "another-controller".into(),
                name: "Future check".into(),
                scope_ref: node,
            })
            .await
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        let context = runtime
            .live_command(Command::Claim {
                session_id: another.clone(),
                worker_id: "worker".into(),
                task_id: None,
                scope_ref: None,
            })
            .await
            .unwrap();
        assert!(
            context["questions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|q| q["answer"] == "Return the configured value unchanged.")
        );
        let task = context["task"]["id"].as_str().unwrap().to_string();
        let attempt = context["task"]["attempt"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        runtime
            .live_command(Command::Activity {
                session_id: another.clone(),
                task_id: task.clone(),
                attempt_id: attempt.clone(),
                phase: "evaluating".into(),
                message: "Reading later generation".into(),
            })
            .await
            .unwrap();
        let reused = runtime
            .live_command(Command::Ask {
                session_id: another.clone(),
                task_id: task,
                attempt_id: attempt,
                question: "Which value should be returned?".into(),
            })
            .await
            .unwrap();
        assert_eq!(reused["reusedAnswer"], true);
        runtime.sync_answer_publications().await.unwrap();
        let state = runtime.live_state().await.unwrap();
        let q = reused["questionId"].as_str().unwrap();
        assert!(state.sessions[&another].questions[q].answer.is_some());
        assert!(state.sessions[&another].answer_publications[q].verified());
        let node = state.sessions[&another].questions[q]
            .node_ref
            .as_ref()
            .unwrap();
        assert_eq!(
            state.nodes[node]
                .input
                .markdown
                .matches("Return the configured value unchanged.")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn failed_publication_keeps_the_answer_and_does_not_release_work() {
        let (_dir, runtime, session, question, _) = fixture().await;
        runtime
            .live
            .lock()
            .await
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .questions
                    .get_mut(&question)
                    .unwrap()
                    .node_ref = Some("removed-node".into());
                Ok(())
            })
            .unwrap();
        assert!(
            runtime
                .live_command(Command::Answer {
                    session_id: session.clone(),
                    question_id: question.clone(),
                    answer: "Keep my accepted decision".into()
                })
                .await
                .is_err()
        );
        let state = runtime.live_state().await.unwrap();
        let q = &state.sessions[&session].questions[&question];
        assert_eq!(q.answer.as_deref(), Some("Keep my accepted decision"));
        assert_eq!(
            state.sessions[&session].tasks[&q.task_id].state,
            TaskState::Blocked
        );
        assert!(
            state.sessions[&session].answer_publications[&question]
                .error
                .is_some()
        );
    }

    #[tokio::test]
    async fn previously_saved_answers_are_backfilled_without_resubmission() {
        let (_dir, runtime, session, question, node) = fixture().await;
        runtime
            .live
            .lock()
            .await
            .transaction(|state| {
                state
                    .sessions
                    .get_mut(&session)
                    .unwrap()
                    .questions
                    .get_mut(&question)
                    .unwrap()
                    .answer = Some("Recover this earlier decision".into());
                Ok(())
            })
            .unwrap();
        runtime.sync_answer_publications().await.unwrap();
        let state = runtime.live_state().await.unwrap();
        assert!(
            state.nodes[&node]
                .input
                .markdown
                .contains("Recover this earlier decision")
        );
        assert!(state.sessions[&session].answer_publications[&question].verified());
    }
}
fn marker(node: &str, question: &Question) -> String {
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let key = crate::content_revision(
        format!(
            "{node}\0{}\0{}",
            normalize(&question.text),
            normalize(question.answer.as_deref().unwrap_or_default())
        )
        .as_bytes(),
    );
    format!("<!-- ssw:accepted-answer:{key} -->")
}
fn append_answer(body: &mut String, node: &str, question: &Question) {
    let marker = marker(node, question);
    if body.contains(&marker) {
        return;
    }
    if !body.contains("## Accepted blocker answers") {
        body.push_str("\n\n## Accepted blocker answers\n\nThese answers belong to this node's design history. Apply them to their stated scope; later explicitly approved decisions supersede earlier conflicting answers. Do not ask these questions again without identifying new contrary guidance.\n");
    }
    body.push_str(&format!("\n{marker}\n\n**Question:** {}\n\n**Accepted answer:**\n\n{}\n\n_Original design generation: {}._\n", question.text.trim(), question.answer.as_deref().unwrap_or_default().trim(), question.generation));
}

impl ProjectRuntime {
    pub(super) async fn answer_and_publish(
        &self,
        session: &str,
        question: &str,
        answer: &str,
    ) -> Result<serde_json::Value> {
        // Persist the user's words before any fallible graph publication, without releasing code work.
        self.live.lock().await.command(Command::Answer {
            session_id: session.into(),
            question_id: question.into(),
            answer: answer.into(),
        })?;
        self.publish_saved_answer(session, question).await?;
        Ok(
            serde_json::json!({"accepted":true,"documentationPublished":true,"liveModelVerified":true}),
        )
    }

    pub(crate) async fn sync_answer_publications(&self) -> Result<()> {
        let state = self.live_state().await?;
        let pending = state.sessions.values().find_map(|session| {
            session.questions.values().find_map(|question| {
                question.answer.as_ref()?;
                let node =
                    target(&state, &session.id, question).and_then(|id| state.nodes.get(&id));
                let fingerprint = node
                    .map(|n| n.input.fingerprint.as_str())
                    .unwrap_or("missing-node");
                let record = session.answer_publications.get(&question.id);
                if record.is_some_and(|p| p.verified()) {
                    return None;
                }
                if record.is_some_and(|p| p.error.is_some() && p.input_fingerprint == fingerprint) {
                    return None;
                }
                Some((session.id.clone(), question.id.clone()))
            })
        });
        if let Some((session, question)) = pending {
            // Errors are persisted beside the answer and visible in the UI. Retry on changed input
            // or an explicit resend, rather than repeatedly rewriting unchanged documents.
            let _ = self.publish_saved_answer(&session, &question).await;
        }
        Ok(())
    }

    async fn publish_saved_answer(&self, session: &str, question: &str) -> Result<()> {
        let _guard = self.answer_publication_lock.lock().await;
        let state = self.live_state().await?;
        let q = state
            .sessions
            .get(session)
            .and_then(|s| s.questions.get(question))
            .ok_or_else(|| Error::Message("question not found".into()))?;
        let node_ref = target(&state, session, q);
        // Read authoritative graph content, not a queue projection racing another reconciliation.
        let (published_nodes, _) = self.graph.live_inventory().await;
        let node = node_ref
            .as_ref()
            .and_then(|id| published_nodes.iter().find(|n| &n.id == id));
        let fingerprint = node
            .map(|n| n.fingerprint.clone())
            .unwrap_or_else(|| "missing-node".into());
        let result = async {
            let node = node.ok_or_else(|| Error::Message("Answer saved, but its original node is missing or the historical task has no node association".into()))?;
            let id = &node.id;
            let mut answers: Vec<_> = state.sessions.values().flat_map(|s| s.questions.values().filter_map(|q|
                (q.answer.is_some() && target(&state, &s.id, q).as_ref() == Some(id)).then_some((s.id.clone(), q.clone())))).collect();
            answers.sort_by(|a,b| a.1.generation.cmp(&b.1.generation).then(a.1.id.cmp(&b.1.id)));
            let mut markdown = node.markdown.clone();
            for (_, answer) in &answers { append_answer(&mut markdown, id, answer); }
            let controller = state.node_owners.get(id).cloned().unwrap_or_else(|| session.to_string());
            let changes = vec![DesignChange::UpdateNode { node_ref: id.clone(), label: None, markdown: Some(markdown.clone()) }];
            let preview = Box::pin(crate::live_design::edit(self, DesignRequest { session_id: controller.clone(), scope_changes: BTreeMap::new(), apply: false, expected_revisions: BTreeMap::new(), changes: changes.clone() })).await?;
            let body_revision = crate::content_revision(node.markdown.as_bytes());
            if preview.documents.iter().filter(|d| d.path.ends_with(".md")).any(|d|
                d.revision != body_revision && d.revision != crate::delivery_protocol::MISSING_REVISION) {
                return Err(Error::Message("Answer saved; node documentation changed before publication. Waiting for current graph revision".into()));
            }
            let published = Box::pin(crate::live_design::edit(self, DesignRequest { session_id: controller, scope_changes: BTreeMap::new(), apply: true,
                expected_revisions: preview.documents.iter().map(|d| (d.path.clone(), d.revision.clone())).collect(), changes })).await?;
            if !published.applied || !published.live_model_verified { return Err(Error::Message("Answer saved, but schematic publication was not verified".into())); }
            let (current, _) = self.graph.live_inventory().await;
            let actual = current.iter().find(|node| &node.id == id).ok_or_else(|| Error::Message("Answer target disappeared during publication".into()))?;
            if actual.markdown != markdown { return Err(Error::Message("Published node answer readback does not match".into())); }
            self.live.lock().await.transaction(|state| {
                for (session, question) in &answers {
                    let s = state.sessions.get_mut(session).unwrap();
                    s.answer_publications.insert(question.id.clone(), AnswerPublication { documents: published.documents.clone(), input_fingerprint: actual.fingerprint.clone(), error: None });
                    let unanswered = s.questions.values().any(|q| q.task_id == question.task_id && q.answer.is_none()
                        && s.tasks.get(&q.task_id).is_some_and(|t| t.generation == q.generation));
                    if let Some(task) = s.tasks.get_mut(&question.task_id) {
                        if task.state == TaskState::Blocked && !unanswered {
                            task.blocker = None;
                            task.state = TaskState::Pending;
                        }
                    }
                }
                Ok(())
            })?;
            Ok(())
        }.await;
        if let Err(error) = &result {
            self.live.lock().await.transaction(|state| {
                let s = state.sessions.get_mut(session).unwrap();
                s.answer_publications.insert(
                    question.into(),
                    AnswerPublication {
                        documents: vec![],
                        input_fingerprint: fingerprint,
                        error: Some(error.to_string()),
                    },
                );
                if let Some(task) = s
                    .tasks
                    .get_mut(&q.task_id)
                    .filter(|t| t.state == TaskState::Blocked)
                {
                    task.blocker = Some(format!(
                        "Answer saved; schematic publication failed: {error}"
                    ));
                }
                Ok(())
            })?;
        }
        result
    }
}
