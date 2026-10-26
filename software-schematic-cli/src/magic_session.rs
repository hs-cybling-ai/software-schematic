//! Durable, object-scoped magic interviews. Recovery files are not schematic sources.
use crate::{
    Error, Result,
    assistant::{AssistantPlan, AssistantTurn},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

pub const VERSION: u32 = 1;
pub const MAX_QUESTIONS: u8 = 4;
const MAX_BYTES: usize = 512 * 1024;
const MAX_SESSIONS: usize = 256;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scope {
    pub diagram_path: String,
    pub kind: String,
    pub object_id: Option<String>,
}
impl Scope {
    pub fn validate(&self) -> Result<()> {
        let p = Path::new(&self.diagram_path);
        if self.diagram_path.is_empty()
            || p.is_absolute()
            || p.components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
            || !["node", "edge", "diagram"].contains(&self.kind.as_str())
            || (self.kind != "diagram"
                && self
                    .object_id
                    .as_deref()
                    .is_none_or(|id| id.is_empty() || id.len() > 128))
            || (self.kind == "diagram" && self.object_id.is_some())
        {
            return Err(Error::Message("Invalid magic object scope".into()));
        }
        Ok(())
    }
    pub fn matches_snapshot(&self, snapshot: &Value) -> bool {
        let id = snapshot["primaryElementId"]
            .as_str()
            .or(snapshot["primaryNodeId"].as_str())
            .or(snapshot["primaryEdgeId"].as_str());
        snapshot["diagramPath"].as_str() == Some(&self.diagram_path)
            && id == self.object_id.as_deref()
            && snapshot["scope"].as_str().unwrap_or("diagram") == self.kind
    }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Session {
    pub version: u32,
    pub id: String,
    pub project_id: String,
    pub scope: Scope,
    pub checkpoint: u64,
    pub question_count: u8,
    pub turns: Vec<AssistantTurn>,
    #[serde(default)]
    pub draft_input: String,
    pub phase: String,
    pub source_revision: String,
    pub proposal: Option<AssistantPlan>,
    pub drafts: Vec<Value>,
    pub diagnostics: Vec<Value>,
    pub last_request_id: Option<String>,
    pub apply_outcomes: Vec<Value>,
    #[serde(default)]
    pub recovery: Option<Value>,
}
impl Session {
    pub fn notes(&self) -> String {
        let mut notes = format!(
            "# Saved diagram design\n\nDiagram: {}\nObject: {}\nQuestions: {}/4\nState: {}\n\n",
            self.scope.diagram_path,
            self.scope
                .object_id
                .as_deref()
                .unwrap_or("Complete diagram"),
            self.question_count,
            self.phase
        );
        if !self.draft_input.is_empty() {
            notes.push_str(&format!("## Unsent draft\n\n{}\n\n", self.draft_input));
        }
        for turn in &self.turns {
            notes.push_str(&format!("## {:?}\n\n{}\n\n", turn.role, turn.text));
        }
        for draft in &self.drafts {
            notes.push_str(&format!(
                "## Draft documentation: {}\n\n{}\n\n",
                draft["nodeId"]
                    .as_str()
                    .or(draft["edgeId"].as_str())
                    .unwrap_or("diagram"),
                draft["markdown"].as_str().unwrap_or_default()
            ));
        }
        for d in &self.diagnostics {
            notes.push_str(&format!(
                "- {}\n",
                d["message"].as_str().unwrap_or("Drawing requires retry")
            ));
        }
        for outcome in &self.apply_outcomes {
            notes.push_str(&format!("\nApplication: {outcome}\n"));
        }
        notes
    }
    pub fn capture_drafts(&mut self, plan: &AssistantPlan) {
        for op in &plan.operations {
            if op["type"]
                .as_str()
                .is_some_and(|t| t.starts_with("replace_") && t.ends_with("_markdown"))
            {
                if let Some(prior) = self.drafts.iter_mut().find(|p| {
                    p["type"] == op["type"]
                        && p["diagramPath"] == op["diagramPath"]
                        && p["nodeId"] == op["nodeId"]
                        && p["edgeId"] == op["edgeId"]
                }) {
                    *prior = op.clone();
                } else {
                    self.drafts.push(op.clone());
                }
            }
        }
    }
}

pub struct Store {
    root: PathBuf,
    project_id: String,
}
impl Store {
    pub fn new(project: &Path) -> Result<Self> {
        let project_id = fs::read_to_string(project.join(".ss/project-id"))?
            .trim()
            .to_owned();
        if project_id.is_empty() {
            return Err(Error::Message("Project identity is missing".into()));
        }
        let root = project.join(".ss/workflows/magic");
        // Never follow a recovery-directory symlink out of the project.
        for path in [
            project.join(".ss"),
            project.join(".ss/workflows"),
            root.clone(),
        ] {
            if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(Error::Message(
                    "Magic recovery directory cannot be a symbolic link".into(),
                ));
            }
        }
        fs::create_dir_all(&root)?;
        Ok(Self { root, project_id })
    }
    pub fn id(&self, scope: &Scope) -> String {
        format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&(&self.project_id, scope)).expect("serializable scope")
            )
        )
    }
    fn path(&self, id: &str) -> Result<PathBuf> {
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Message("Invalid magic session identity".into()));
        }
        let path = self.root.join(id);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(Error::Message(
                "Magic session cannot be a symbolic link".into(),
            ));
        }
        Ok(path)
    }
    pub fn load(&self, id: &str) -> Result<Session> {
        let path = self.path(id)?.join("session.json");
        if fs::symlink_metadata(&path)?.file_type().is_symlink() {
            return Err(Error::Message(
                "Magic checkpoint cannot be a symbolic link".into(),
            ));
        }
        if fs::metadata(&path)?.len() > MAX_BYTES as u64 {
            return Err(Error::Message(
                "Saved magic session exceeds its limit".into(),
            ));
        }
        let s: Session = serde_json::from_slice(&fs::read(path)?).map_err(|_| {
            Error::Message("Saved magic session is unreadable; it has been preserved".into())
        })?;
        s.scope.validate()?;
        if s.version != VERSION
            || s.project_id != self.project_id
            || s.id != id
            || self.id(&s.scope) != id
            || s.question_count > MAX_QUESTIONS
        {
            return Err(Error::Message(
                "Saved magic session has incompatible identity or version; it has been preserved"
                    .into(),
            ));
        }
        Ok(s)
    }
    pub fn open(&self, scope: Scope) -> Result<Session> {
        scope.validate()?;
        let id = self.id(&scope);
        if self.path(&id)?.join("session.json").exists() {
            return self.load(&id);
        }
        if fs::read_dir(&self.root)?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .count()
            >= MAX_SESSIONS
        {
            return Err(Error::Message("Saved design capacity is full; export and delete an old object session before starting another".into()));
        }
        let s = Session {
            version: VERSION,
            id,
            project_id: self.project_id.clone(),
            scope,
            checkpoint: 0,
            question_count: 0,
            turns: vec![],
            draft_input: String::new(),
            phase: "interview".into(),
            source_revision: String::new(),
            proposal: None,
            drafts: vec![],
            diagnostics: vec![],
            last_request_id: None,
            apply_outcomes: vec![],
            recovery: None,
        };
        self.save(&s)?;
        Ok(s)
    }
    pub fn save(&self, s: &Session) -> Result<()> {
        if s.version != VERSION
            || s.project_id != self.project_id
            || self.id(&s.scope) != s.id
            || s.question_count > MAX_QUESTIONS
        {
            return Err(Error::Message("Invalid magic checkpoint".into()));
        }
        let bytes = serde_json::to_vec_pretty(s)
            .map_err(|_| Error::Message("Cannot encode design checkpoint".into()))?;
        if bytes.len() > MAX_BYTES {
            return Err(Error::Message(
                "Design checkpoint is full; export notes before starting fresh".into(),
            ));
        }
        let directory = self.path(&s.id)?;
        fs::create_dir_all(&directory)?;
        atomic(&directory.join("session.json"), &bytes)?;
        // JSON is the authoritative checkpoint; Markdown is an exportable projection.
        atomic(&directory.join("notes.md"), s.notes().as_bytes())?;
        Ok(())
    }
    pub fn export(&self, id: &str) -> Result<String> {
        if let Ok(session) = self.load(id) {
            return Ok(session.notes());
        }
        let path = self.path(id)?.join("notes.md");
        if fs::symlink_metadata(&path)?.file_type().is_symlink()
            || fs::metadata(&path)?.len() > MAX_BYTES as u64
        {
            return Err(Error::Message("Saved notes cannot be read safely".into()));
        }
        Ok(fs::read_to_string(path)?)
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        fs::remove_dir_all(self.path(id)?)?;
        Ok(())
    }
    pub fn list(&self) -> Result<Vec<Value>> {
        let mut records = vec![];
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().into_owned();
            if let Ok(s) = self.load(&id) {
                records.push(serde_json::json!({"id":s.id,"scope":s.scope,"phase":s.phase,"checkpoint":s.checkpoint}));
            }
        }
        Ok(records)
    }
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_extension(format!("{:032x}.tmp", rand::random::<u128>()));
    let result = (|| -> Result<()> {
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        #[cfg(unix)]
        {
            fs::File::open(path.parent().unwrap())?.sync_all()?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> tempfile::TempDir {
        let p = tempfile::tempdir().unwrap();
        fs::create_dir(p.path().join(".ss")).unwrap();
        fs::write(p.path().join(".ss/project-id"), "project-one").unwrap();
        p
    }
    fn scope(id: &str) -> Scope {
        Scope {
            diagram_path: "sales/Checkout/main.bpmn".into(),
            kind: "node".into(),
            object_id: Some(id.into()),
        }
    }
    #[test]
    fn object_isolation_and_restart() {
        let p = fixture();
        let store = Store::new(p.path()).unwrap();
        let mut a = store.open(scope("Task_A")).unwrap();
        a.question_count = 4;
        a.phase = "recoverableError".into();
        a.drafts.push(serde_json::json!({"type":"replace_node_markdown","nodeId":"Task_A","markdown":"Keep these decisions"}));
        store.save(&a).unwrap();
        let restarted = Store::new(p.path()).unwrap();
        let restored = restarted.open(scope("Task_A")).unwrap();
        assert_eq!(restored.question_count, 4);
        assert!(restored.notes().contains("Keep these decisions"));
        assert_eq!(restarted.open(scope("Task_B")).unwrap().question_count, 0);
    }
    #[test]
    fn interrupted_write_and_identity_protection() {
        let p = fixture();
        let store = Store::new(p.path()).unwrap();
        let a = store.open(scope("Task_A")).unwrap();
        fs::write(
            store.path(&a.id).unwrap().join("session.incomplete.tmp"),
            "broken",
        )
        .unwrap();
        assert_eq!(store.load(&a.id).unwrap().id, a.id);
        fs::write(p.path().join(".ss/project-id"), "different").unwrap();
        assert!(Store::new(p.path()).unwrap().load(&a.id).is_err());
        assert!(store.path("../escape").is_err());
    }
    #[test]
    fn failed_save_preserves_prior_checkpoint() {
        let p = fixture();
        let store = Store::new(p.path()).unwrap();
        let mut a = store.open(scope("Task_A")).unwrap();
        a.phase = "x".repeat(MAX_BYTES);
        assert!(store.save(&a).is_err());
        assert_eq!(store.load(&a.id).unwrap().phase, "interview");
    }
    #[test]
    fn corrupt_record_keeps_exportable_notes_and_draft() {
        let p = fixture();
        let store = Store::new(p.path()).unwrap();
        let mut session = store.open(scope("Task_A")).unwrap();
        session.draft_input = "Unsent but saved decision".into();
        store.save(&session).unwrap();
        assert_eq!(
            store.load(&session.id).unwrap().draft_input,
            session.draft_input
        );
        fs::write(
            store.path(&session.id).unwrap().join("session.json"),
            "broken",
        )
        .unwrap();
        assert!(store.load(&session.id).is_err());
        assert!(
            store
                .export(&session.id)
                .unwrap()
                .contains("Unsent but saved decision")
        );
    }
    #[test]
    fn capacity_preserves_existing_sessions() {
        let p = fixture();
        let store = Store::new(p.path()).unwrap();
        let first = store.open(scope("Task_A")).unwrap();
        for n in 1..MAX_SESSIONS {
            fs::create_dir(store.root.join(format!("{n:064x}"))).unwrap();
        }
        assert!(store.open(scope("Task_B")).is_err());
        assert_eq!(store.open(scope("Task_A")).unwrap().id, first.id);
    }
}
