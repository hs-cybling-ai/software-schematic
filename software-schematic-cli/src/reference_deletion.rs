//! Recoverable, revision-checked removal of composition references.
use crate::*;
use quick_xml::{Reader, events::Event};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Reference {
    source: String,
    id: String,
    target: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preview {
    id: String,
    source: String,
    ids: Vec<String>,
    revision: String,
    references: Vec<Reference>,
    targets: Vec<Target>,
    local_documents: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Target {
    path: String,
    exists: bool,
    callers: Vec<Reference>,
    files: Vec<String>,
    archiveable: bool,
    reason: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Prepare {
    source: String,
    ids: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    id: String,
    xml: String,
    archive: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Journal {
    id: String,
    source: String,
    phase: String,
    archive: bool,
    before: BTreeMap<String, Option<String>>,
    after: BTreeMap<String, Option<String>>,
}
#[derive(Deserialize)]
struct Identity {
    id: String,
}
#[derive(Deserialize)]
struct ShowLink {
    source: String,
    target: String,
}

fn check_confined(project: &Path, path: &Path) -> Result<()> {
    if !path.starts_with(project) {
        return Err(error("managed path escapes project"));
    }
    let mut ancestor = path;
    while !ancestor.exists() {
        ancestor = ancestor
            .parent()
            .ok_or_else(|| error("invalid managed path"))?;
    }
    if !ancestor
        .canonicalize()?
        .starts_with(project.canonicalize()?)
    {
        return Err(error(
            "managed path escapes project through a symbolic link",
        ));
    }
    Ok(())
}
fn durable_remove(path: &Path) -> Result<()> {
    fs::remove_file(path)?;
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}
fn durable_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().ok_or_else(|| error("invalid archive file"))?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".deletion-{:032x}.tmp", rand::random::<u128>()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    #[cfg(windows)]
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(&temporary, path)?;
    #[cfg(unix)]
    {
        fs::File::open(parent)?.sync_all()?;
        if let Some(grandparent) = parent.parent() {
            fs::File::open(grandparent)?.sync_all()?;
        }
    }
    Ok(())
}

fn error(message: impl Into<String>) -> Error {
    Error::Message(message.into())
}
fn store(state: &AppState) -> Result<PathBuf> {
    let root = state.project.join(".ss/archives");
    check_confined(&state.project, &root)?;
    fs::create_dir_all(&root)?;
    if !root
        .canonicalize()?
        .starts_with(state.project.canonicalize()?)
    {
        return Err(error("archive directory escapes project"));
    }
    Ok(root)
}
fn identity(id: &str) -> Result<&str> {
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err(error("invalid archive identity"));
    }
    Ok(id)
}
fn journal_path(state: &AppState, id: &str) -> Result<PathBuf> {
    let p = store(state)?.join(identity(id)?).join("manifest.json");
    check_confined(&state.project, &p)?;
    Ok(p)
}
fn physical(state: &AppState, path: &str) -> Result<Option<String>> {
    let p = if path == "@discovery" {
        discovery_path(state)?
    } else {
        state.resolve(path, true)?
    };
    if p.exists() {
        Ok(Some(fs::read_to_string(p)?))
    } else {
        Ok(None)
    }
}
fn discovery_path(state: &AppState) -> Result<PathBuf> {
    let p = state.project.join(".ss/reference-discovery.json");
    check_confined(&state.project, &p)?;
    if p.exists() && !p.canonicalize()?.starts_with(state.project.canonicalize()?) {
        return Err(error("discovery state escapes project"));
    }
    Ok(p)
}
fn suppressions(state: &AppState) -> Result<BTreeSet<(String, String)>> {
    Ok(match physical(state, "@discovery")? {
        Some(s) => serde_json::from_str(&s)?,
        None => BTreeSet::new(),
    })
}
fn xml_files(state: &AppState) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    for e in WalkDir::new(state.schematics.as_path()).follow_links(false) {
        let e = e?;
        if e.file_type().is_symlink() {
            return Err(error(
                "reference scan requires schematics without symbolic links",
            ));
        }
        if e.file_type().is_file()
            && e.path()
                .extension()
                .is_some_and(|s| s == "bpmn" || s == "cmmn")
        {
            paths.push(
                e.path()
                    .strip_prefix(state.schematics.as_path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    paths.sort();
    Ok(paths)
}
fn revision(state: &AppState) -> Result<String> {
    let mut content = BTreeMap::new();
    for e in WalkDir::new(state.schematics.as_path()).follow_links(false) {
        let e = e?;
        if e.file_type().is_symlink() {
            return Err(error("reference scan cannot follow symbolic links"));
        }
        if e.file_type().is_file()
            && e.path()
                .extension()
                .is_some_and(|ext| ext == "bpmn" || ext == "cmmn" || ext == "md")
        {
            let path = e
                .path()
                .strip_prefix(state.schematics.as_path())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let value = physical(state, &path)?.map(|v| {
                if path.ends_with(".md") {
                    embedding_document::parse_markdown(&v).body
                } else {
                    v
                }
            });
            content.insert(path.clone(), value);
        }
    }
    content.insert("@discovery".into(), physical(state, "@discovery")?);
    Ok(content_revision(&serde_json::to_vec(&content)?))
}

// Read occurrences, resolving CMMN plan items through their definition references.
fn references(source: &str, xml: &str) -> Result<Vec<Reference>> {
    let mut reader = Reader::from_str(xml);
    let mut records: Vec<(String, BTreeMap<String, String>, String)> = Vec::new();
    let default_package = if source.ends_with(".bpmn") {
        source
            .trim_end_matches("/main.bpmn")
            .rsplit_once('/')
            .map(|(p, _)| p.replace('/', "."))
            .unwrap_or_default()
    } else {
        source
            .strip_suffix("/main.cmmn")
            .unwrap_or("")
            .replace('/', ".")
    };
    let mut package = default_package;
    let mut stack: Vec<String> = Vec::new();
    loop {
        match reader
            .read_event()
            .map_err(|e| error(format!("invalid diagram XML: {e}")))?
        {
            Event::Start(e) | Event::Empty(e) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let mut attrs = BTreeMap::new();
                for a in e.attributes() {
                    let a = a.map_err(|e| error(e.to_string()))?;
                    attrs.insert(
                        String::from_utf8_lossy(a.key.as_ref()).into_owned(),
                        a.decode_and_unescape_value(reader.decoder())
                            .map_err(|e| error(e.to_string()))?
                            .into_owned(),
                    );
                }
                if !attrs.contains_key("ssw:architecturalName") {
                    if let Some(name) = attrs.get("ssw:name").cloned() {
                        attrs.insert("ssw:architecturalName".into(), name);
                    }
                }
                if tag == "definitions" {
                    if let Some(p) = attrs.get("ssw:packageName") {
                        package = p.clone();
                    }
                }
                let parent = stack.last().cloned().unwrap_or_else(|| package.clone());
                let scoped = if matches!(tag.as_str(), "case" | "casePlanModel" | "stage") {
                    attrs
                        .get("ssw:architecturalName")
                        .filter(|n| validate_package_name(n).is_ok())
                        .cloned()
                        .unwrap_or(parent.clone())
                } else {
                    parent.clone()
                };
                records.push((tag, attrs, scoped.clone()));
                // Empty events do not change scope; read_event's position identifies '/>'.
                let end = reader.buffer_position() as usize;
                if !xml[..end].ends_with("/>") {
                    stack.push(scoped);
                }
            }
            Event::End(_) => {
                stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(error("incomplete diagram XML"));
    }
    let definitions: BTreeMap<_, _> = records
        .iter()
        .filter_map(|(tag, a, p)| a.get("id").map(|id| (id.clone(), (tag, a, p))))
        .collect();
    let mut out = Vec::new();
    for (tag, attrs, scope) in &records {
        let Some(id) = attrs.get("id") else { continue };
        let (kind, data, owning) = if tag == "planItem" {
            let Some((kind, data, p)) = attrs.get("definitionRef").and_then(|d| definitions.get(d))
            else {
                continue;
            };
            let _ = p;
            (*kind, *data, scope)
        } else {
            // CMMN task definitions are not separate callers when a plan item uses them.
            if matches!(tag.as_str(), "caseTask" | "processTask") {
                continue;
            }
            if records
                .iter()
                .any(|(t, a, _)| t == "planItem" && a.get("definitionRef") == Some(id))
            {
                continue;
            }
            (tag, attrs, scope)
        };
        if !matches!(
            kind.as_str(),
            "callActivity" | "subProcess" | "processTask" | "caseTask"
        ) {
            continue;
        }
        let Some(name) = attrs
            .get("ssw:architecturalName")
            .or_else(|| data.get("ssw:architecturalName"))
        else {
            continue;
        };
        if name.contains('#') || name.is_empty() {
            continue;
        }
        let target = if kind == "caseTask" {
            if validate_package_name(name).is_err() {
                continue;
            }
            format!("{}/main.cmmn", name.replace('.', "/"))
        } else {
            let qualified = if name.contains('.') {
                name.clone()
            } else if !owning.is_empty() {
                format!("{owning}.{name}")
            } else {
                continue;
            };
            if validate_qualified_process_name(&qualified).is_err() {
                continue;
            }
            format!("{}/main.bpmn", qualified.replace('.', "/"))
        };
        out.push(Reference {
            source: source.into(),
            id: id.clone(),
            target,
        });
    }
    Ok(out)
}
fn documentation(source: &str, id: &str) -> String {
    let dir = Path::new(source).parent().unwrap();
    dir.join("docs")
        .join(format!("{id}.md"))
        .to_string_lossy()
        .replace('\\', "/")
}
fn owned_files(state: &AppState, target: &str) -> Result<Vec<String>> {
    let mut out = vec![target.to_string()];
    let xml = physical(state, target)?.unwrap_or_default();
    let parent = Path::new(target).parent().unwrap();
    let other = parent.join(if target.ends_with(".bpmn") {
        "main.cmmn"
    } else {
        "main.bpmn"
    });
    // A mixed folder shares Markdown paths: retain all ambiguous documentation.
    if state.schematics.join(other).exists() {
        return Ok(out);
    }
    out.push(parent.join("main.md").to_string_lossy().replace('\\', "/"));
    let mut r = Reader::from_str(&xml);
    loop {
        match r.read_event().map_err(|e| error(e.to_string()))? {
            Event::Start(e) | Event::Empty(e) => {
                for a in e.attributes() {
                    let a = a.map_err(|e| error(e.to_string()))?;
                    if a.key.as_ref() == b"id" {
                        let id = a
                            .decode_and_unescape_value(r.decoder())
                            .map_err(|e| error(e.to_string()))?;
                        out.push(documentation(target, &id));
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    out.retain(|p| state.schematics.join(p).is_file());
    out.sort();
    out.dedup();
    Ok(out)
}
fn prepare(state: &AppState, input: Prepare) -> Result<Preview> {
    let source_xml =
        physical(state, &input.source)?.ok_or_else(|| error("source diagram missing"))?;
    let ids: BTreeSet<_> = input.ids.iter().cloned().collect();
    let selected: Vec<_> = references(&input.source, &source_xml)?
        .into_iter()
        .filter(|r| ids.contains(&r.id))
        .collect();
    for id in &input.ids {
        crate::validate_id(id)?;
    }
    let mut all = Vec::new();
    for p in xml_files(state)? {
        all.extend(references(&p, &physical(state, &p)?.unwrap())?);
    }
    let targets: BTreeSet<_> = selected.iter().map(|r| r.target.clone()).collect();
    let mut groups = Vec::new();
    for path in targets {
        let exists = physical(state, &path)?.is_some();
        let callers = all
            .iter()
            .filter(|r| r.target == path && !(r.source == input.source && ids.contains(&r.id)))
            .cloned()
            .collect();
        groups.push(Target {
            archiveable: false,
            reason: String::new(),
            files: if exists {
                owned_files(state, &path)?
            } else {
                vec![]
            },
            path,
            exists,
            callers,
        });
    }
    let mut candidates: BTreeSet<String> = groups
        .iter()
        .filter(|t| {
            t.exists && t.path != input.source && t.path != "main.cmmn" && t.path != "main.bpmn"
        })
        .map(|t| t.path.clone())
        .collect();
    loop {
        let blocked: Vec<_> = groups
            .iter()
            .filter(|t| {
                candidates.contains(&t.path)
                    && t.callers.iter().any(|c| !candidates.contains(&c.source))
            })
            .map(|t| t.path.clone())
            .collect();
        if blocked.is_empty() {
            break;
        }
        for p in blocked {
            candidates.remove(&p);
        }
    }
    for target in &mut groups {
        target.archiveable = candidates.contains(&target.path);
        target.reason = if !target.exists {
            "No target files exist.".into()
        } else if target.path == "main.cmmn"
            || target.path == "main.bpmn"
            || target.path == input.source
        {
            "The root or source diagram is retained.".into()
        } else if !target.archiveable {
            "Shared target retained for remaining callers.".into()
        } else {
            "Unused target can be archived. Independently owned descendants are retained.".into()
        };
    }
    let mut local: Vec<_> = input
        .ids
        .iter()
        .map(|id| documentation(&input.source, id))
        .filter(|p| state.schematics.join(p).is_file())
        .collect();
    // Documentation shared by a sibling format is never exclusively occurrence-owned.
    let sibling = input.source.replace(".bpmn", ".cmmn");
    if sibling != input.source && state.schematics.join(&sibling).exists() {
        local.clear();
    }
    let sibling = input.source.replace(".cmmn", ".bpmn");
    if sibling != input.source && state.schematics.join(&sibling).exists() {
        local.clear();
    }
    Ok(Preview {
        id: format!("deletion-{:032x}", rand::random::<u128>()),
        source: input.source,
        ids: input.ids,
        revision: revision(state)?,
        references: selected,
        targets: groups,
        local_documents: local,
    })
}
async fn save_json(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    durable_write(path, &serde_json::to_vec_pretty(value)?)
}
async fn apply_map(state: &AppState, map: &BTreeMap<String, Option<String>>) -> Result<()> {
    for (path, content) in map {
        let p = if path == "@discovery" {
            discovery_path(state)?
        } else {
            state.resolve(path, true)?
        };
        if let Some(text) = content {
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            durable_write(&p, text.as_bytes())?;
        } else if p.exists() {
            durable_remove(&p)?;
        }
    }
    Ok(())
}
fn matches_map(state: &AppState, map: &BTreeMap<String, Option<String>>) -> Result<bool> {
    for (p, c) in map {
        if physical(state, p)? != *c {
            return Ok(false);
        }
    }
    Ok(true)
}
async fn notify(state: &AppState, journal: &Journal, restoring: bool) {
    let map = if restoring {
        &journal.before
    } else {
        &journal.after
    };
    for (p, c) in map {
        if p != "@discovery" {
            let _ = state
                .notify_document_changed(
                    p,
                    if c.is_some() {
                        schematic_mcp::DocumentChangeKind::Replaced
                    } else {
                        schematic_mcp::DocumentChangeKind::Deleted
                    },
                )
                .await;
        }
    }
}
async fn commit(state: &AppState, input: Commit) -> Result<Journal> {
    let path = journal_path(state, &input.id)?;
    if path.exists() {
        let j: Journal = serde_json::from_slice(&fs::read(path)?)?;
        if j.phase == "committed" {
            return Ok(j);
        }
        return Err(error("deletion requires recovery before retry"));
    }
    let preview_path = store(state)?.join(format!("{}.json", identity(&input.id)?));
    let preview: Preview = serde_json::from_slice(&fs::read(preview_path)?)?;
    if revision(state)? != preview.revision {
        return Err(error("project changed; refresh deletion confirmation"));
    }
    let after_refs = references(&preview.source, &input.xml)?;
    if after_refs.iter().any(|r| preview.ids.contains(&r.id)) {
        return Err(error("selected references remain in updated diagram"));
    }
    // Never archive a root, current source, or a target with remaining callers.
    let mut archived: BTreeSet<String> = BTreeSet::new();
    if input.archive {
        archived.extend(preview.local_documents.iter().cloned());
        let mut eligible: BTreeSet<String> = preview
            .targets
            .iter()
            .filter(|t| {
                t.exists
                    && t.path != preview.source
                    && t.path != "main.cmmn"
                    && t.path != "main.bpmn"
                    && !after_refs.iter().any(|r| r.target == t.path)
            })
            .map(|t| t.path.clone())
            .collect();
        loop {
            let blocked: Vec<_> = preview
                .targets
                .iter()
                .filter(|t| {
                    eligible.contains(&t.path)
                        && t.callers.iter().any(|c| !eligible.contains(&c.source))
                })
                .map(|t| t.path.clone())
                .collect();
            if blocked.is_empty() {
                break;
            }
            for p in blocked {
                eligible.remove(&p);
            }
        }
        for target in &preview.targets {
            if eligible.contains(&target.path) {
                archived.extend(target.files.iter().cloned());
            }
        }
    }
    let mut before = BTreeMap::new();
    let mut after = BTreeMap::new();
    for p in archived {
        before.insert(p.clone(), physical(state, &p)?);
        after.insert(p, None);
    }
    before.insert(preview.source.clone(), physical(state, &preview.source)?);
    after.insert(preview.source.clone(), Some(input.xml));
    before.insert("@discovery".into(), physical(state, "@discovery")?);
    let mut suppressed = suppressions(state)?;
    for r in &preview.references {
        if r.target.ends_with(".cmmn") {
            suppressed.insert((r.source.clone(), r.target.clone()));
        }
    }
    after.insert(
        "@discovery".into(),
        Some(serde_json::to_string(&suppressed)?),
    );
    let mut j = Journal {
        id: input.id,
        source: preview.source,
        phase: "prepared".into(),
        archive: input.archive,
        before,
        after,
    };
    save_json(&path, &j).await?;
    if let Err(e) = apply_map(state, &j.after).await {
        apply_map(state, &j.before).await?;
        j.phase = "rolledBack".into();
        save_json(&path, &j).await?;
        return Err(e);
    }
    j.phase = "committed".into();
    save_json(&path, &j).await?;
    Ok(j)
}
// Startup recovery rolls an interrupted transaction back; never overwrite an unrelated edit.
pub(crate) fn recover(project: &Path) -> Result<()> {
    let root = project.join(".ss/archives");
    check_confined(project, &root)?;
    if !root.exists() {
        return Ok(());
    }
    for e in fs::read_dir(root)? {
        let path = e?.path().join("manifest.json");
        check_confined(project, &path)?;
        if !path.is_file() {
            continue;
        }
        let mut j: Journal = serde_json::from_slice(&fs::read(&path)?)?;
        if !matches!(j.phase.as_str(), "prepared" | "restoring") {
            continue;
        }
        for (p, old) in &j.before {
            let dest = if p == "@discovery" {
                project.join(".ss/reference-discovery.json")
            } else {
                if Path::new(p)
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
                {
                    return Err(error("invalid recovery path"));
                }
                project.join("schematics").join(p)
            };
            if dest.exists() && !dest.canonicalize()?.starts_with(project.canonicalize()?) {
                return Err(error("recovery path escapes project"));
            }
            let current = if dest.exists() {
                Some(fs::read_to_string(&dest)?)
            } else {
                None
            };
            if &current != old && j.after.get(p) != Some(&current) {
                return Err(error("archive recovery conflicts with newer content"));
            }
        }
        let desired = if j.phase == "restoring" {
            &j.after
        } else {
            &j.before
        };
        for (p, c) in desired {
            let dest = if p == "@discovery" {
                project.join(".ss/reference-discovery.json")
            } else {
                project.join("schematics").join(p)
            };
            if let Some(c) = c {
                fs::create_dir_all(dest.parent().unwrap())?;
                durable_write(&dest, c.as_bytes())?;
            } else if dest.exists() {
                durable_remove(&dest)?;
            }
        }
        j.phase = if j.phase == "restoring" {
            "committed"
        } else {
            "rolledBack"
        }
        .into();
        durable_write(&path, &serde_json::to_vec_pretty(&j)?)?;
    }
    Ok(())
}

pub(crate) fn blocks_recreation(state: &AppState, path: &str) -> Result<bool> {
    if state.resolve(path, true)?.exists() {
        return Ok(false);
    }
    for j in journals(state)? {
        if j.phase == "committed" && j.after.get(path) == Some(&None) {
            return Ok(true);
        }
    }
    Ok(false)
}
fn journals(state: &AppState) -> Result<Vec<Journal>> {
    let mut out: Vec<Journal> = Vec::new();
    for e in fs::read_dir(store(state)?)? {
        let p = e?.path().join("manifest.json");
        check_confined(&state.project, &p)?;
        if p.is_file() {
            out.push(serde_json::from_slice(&fs::read(p)?)?);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}
async fn preview_route(
    State(state): State<AppState>,
    Json(input): Json<Prepare>,
) -> Result<Json<Preview>> {
    let _g = state.document_write_lock.lock().await;
    let p = prepare(&state, input)?;
    save_json(&store(&state)?.join(format!("{}.json", p.id)), &p).await?;
    Ok(Json(p))
}
async fn commit_route(
    State(state): State<AppState>,
    Json(input): Json<Commit>,
) -> Result<Json<Journal>> {
    let g = state.document_write_lock.lock().await;
    let j = commit(&state, input).await?;
    drop(g);
    notify(&state, &j, false).await;
    Ok(Json(j))
}
async fn restore_route(
    State(state): State<AppState>,
    Json(input): Json<Identity>,
) -> Result<Json<Journal>> {
    let g = state.document_write_lock.lock().await;
    let path = journal_path(&state, &input.id)?;
    let mut j: Journal = serde_json::from_slice(&fs::read(&path)?)?;
    if j.phase == "restored" {
        return Ok(Json(j));
    }
    if j.phase != "committed" || !matches_map(&state, &j.after)? {
        return Err(error(
            "restore conflicts with newer content; archive retained",
        ));
    }
    j.phase = "restoring".into();
    save_json(&path, &j).await?;
    if let Err(e) = apply_map(&state, &j.before).await {
        apply_map(&state, &j.after).await?;
        j.phase = "committed".into();
        save_json(&path, &j).await?;
        return Err(e);
    }
    j.phase = "restored".into();
    save_json(&path, &j).await?;
    drop(g);
    notify(&state, &j, true).await;
    Ok(Json(j))
}
async fn list_route(State(state): State<AppState>) -> Result<Json<Vec<serde_json::Value>>> {
    let _g = state.document_write_lock.lock().await;
    Ok(Json(journals(&state)?.iter().map(|j| serde_json::json!({"id":j.id,"source":j.source,"phase":j.phase,"archive":j.archive,"files":j.after.iter().filter(|(_,v)|v.is_none()).map(|(p,_)|p).collect::<Vec<_>>()})).collect()))
}
async fn discovery_route(
    State(state): State<AppState>,
) -> Result<Json<BTreeSet<(String, String)>>> {
    Ok(Json(suppressions(&state)?))
}
async fn show_route(
    State(state): State<AppState>,
    Json(input): Json<ShowLink>,
) -> Result<StatusCode> {
    let _g = state.document_write_lock.lock().await;
    state.resolve(&input.source, false)?;
    state.resolve(&input.target, false)?;
    let mut s = suppressions(&state)?;
    s.remove(&(input.source, input.target));
    save_json(&discovery_path(&state)?, &s).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/reference-deletions/preview", post(preview_route))
        .route("/api/reference-deletions/commit", post(commit_route))
        .route("/api/reference-deletions/restore", post(restore_route))
        .route("/api/reference-deletions", get(list_route))
        .route("/api/reference-discovery", get(discovery_route))
        .route("/api/reference-discovery/show", post(show_route))
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        error(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("schematics/sales/Order/docs")).unwrap();
        fs::create_dir_all(dir.path().join(".ss")).unwrap();
        let state = AppState::new(dir.path()).unwrap();
        fs::write(state.schematics.join("main.cmmn"), "<definitions/>").unwrap();
        fs::write(
            state.schematics.join("sales/Order/main.bpmn"),
            "<definitions><task id=\"Task_1\"/></definitions>",
        )
        .unwrap();
        fs::write(
            state.schematics.join("sales/Order/main.md"),
            "# Process\nExact documentation\n",
        )
        .unwrap();
        fs::write(
            state.schematics.join("sales/Order/docs/Task_1.md"),
            "# Task\n",
        )
        .unwrap();
        (dir, state)
    }
    fn caller(id: &str) -> String {
        format!(
            "<definitions><callActivity id=\"{id}\" ssw:architecturalName=\"sales.Order\"/></definitions>"
        )
    }
    async fn preview(state: &AppState, source: &str, ids: &[&str]) -> Preview {
        let p = prepare(
            state,
            Prepare {
                source: source.into(),
                ids: ids.iter().map(|s| s.to_string()).collect(),
            },
        )
        .unwrap();
        save_json(&store(state).unwrap().join(format!("{}.json", p.id)), &p)
            .await
            .unwrap();
        p
    }
    #[test]
    fn resolves_short_names_and_cmmn_occurrences_with_package_scope() {
        let bpmn = "<definitions><callActivity id=\"A\" ssw:architecturalName=\"Order\"/><subProcess id=\"inline\"/><task id=\"T\"/></definitions>";
        let r = references("sales/Parent/main.bpmn", bpmn).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].target, "sales/Order/main.bpmn");
        let cmmn = "<definitions ssw:packageName=\"sales\"><case><casePlanModel><planItem id=\"P\" definitionRef=\"D\"/><processTask id=\"D\" ssw:architecturalName=\"Order\"/><planItem id=\"Link\" definitionRef=\"K\" ssw:architecturalName=\"sales.nested\"/><caseTask id=\"K\"/></casePlanModel></case></definitions>";
        let r = references("main.cmmn", cmmn).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, "P");
        assert_eq!(r[0].target, "sales/Order/main.bpmn");
        assert_eq!(r[1].target, "sales/nested/main.cmmn");
    }
    #[tokio::test]
    async fn shared_target_survives_and_last_caller_archive_can_be_restored() {
        let (_dir, state) = fixture();
        fs::write(state.schematics.join("one.bpmn"), caller("A")).unwrap();
        fs::write(state.schematics.join("two.bpmn"), caller("B")).unwrap();
        let p = preview(&state, "one.bpmn", &["A"]).await;
        assert_eq!(p.targets[0].callers.len(), 1);
        let j = commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        assert!(state.schematics.join("sales/Order/main.bpmn").exists());
        let p = preview(&state, "two.bpmn", &["B"]).await;
        let j2 = commit(
            &state,
            Commit {
                id: p.id.clone(),
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        assert!(!state.schematics.join("sales/Order/main.bpmn").exists());
        assert!(blocks_recreation(&state, "sales/Order/main.bpmn").unwrap());
        let retried = commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        assert_eq!(retried.id, j2.id);
        let _ = restore_route(State(state.clone()), Json(Identity { id: j2.id }))
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(state.schematics.join("sales/Order/main.md")).unwrap(),
            "# Process\nExact documentation\n"
        );
        assert_eq!(
            fs::read_to_string(state.schematics.join("two.bpmn")).unwrap(),
            caller("B")
        );
        assert_eq!(j.phase, "committed");
    }
    #[tokio::test]
    async fn stale_confirmation_is_rejected_before_mutation() {
        let (_dir, state) = fixture();
        fs::write(state.schematics.join("one.bpmn"), caller("A")).unwrap();
        let p = preview(&state, "one.bpmn", &["A"]).await;
        fs::write(state.schematics.join("two.bpmn"), caller("B")).unwrap();
        assert!(
            commit(
                &state,
                Commit {
                    id: p.id,
                    xml: "<definitions/>".into(),
                    archive: true
                }
            )
            .await
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(state.schematics.join("one.bpmn")).unwrap(),
            caller("A")
        );
    }
    #[tokio::test]
    async fn retained_package_stays_suppressed_after_reload_and_can_be_shown() {
        let (dir, state) = fixture();
        fs::create_dir_all(state.schematics.join("sales")).unwrap();
        fs::write(state.schematics.join("sales/main.cmmn"), "<definitions/>").unwrap();
        let source = "<definitions><planItem id=\"P\" definitionRef=\"D\" ssw:architecturalName=\"sales\"/><caseTask id=\"D\"/></definitions>";
        fs::write(state.schematics.join("main.cmmn"), source).unwrap();
        let p = preview(&state, "main.cmmn", &["P"]).await;
        commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: false,
            },
        )
        .await
        .unwrap();
        let reloaded = AppState::new(dir.path()).unwrap();
        assert!(
            suppressions(&reloaded)
                .unwrap()
                .contains(&("main.cmmn".into(), "sales/main.cmmn".into()))
        );
        assert!(state.schematics.join("sales/main.cmmn").exists());
        show_route(
            State(reloaded.clone()),
            Json(ShowLink {
                source: "main.cmmn".into(),
                target: "sales/main.cmmn".into(),
            }),
        )
        .await
        .unwrap();
        assert!(suppressions(&reloaded).unwrap().is_empty());
    }
    #[tokio::test]
    async fn restore_refuses_newer_content_without_losing_archive() {
        let (_dir, state) = fixture();
        fs::write(state.schematics.join("one.bpmn"), caller("A")).unwrap();
        let p = preview(&state, "one.bpmn", &["A"]).await;
        let j = commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        fs::write(
            state.schematics.join("sales/Order/main.md"),
            "Newer documentation",
        )
        .unwrap();
        assert!(
            restore_route(State(state.clone()), Json(Identity { id: j.id.clone() }))
                .await
                .is_err()
        );
        assert_eq!(
            fs::read_to_string(state.schematics.join("sales/Order/main.md")).unwrap(),
            "Newer documentation"
        );
        assert!(journal_path(&state, &j.id).unwrap().exists());
    }
    #[tokio::test]
    async fn archive_preserves_nested_and_mixed_folder_content_and_ignores_missing_targets() {
        let (_dir, state) = fixture();
        fs::write(state.schematics.join("one.bpmn"), caller("A")).unwrap();
        fs::create_dir_all(state.schematics.join("sales/Order/Child")).unwrap();
        fs::write(
            state.schematics.join("sales/Order/Child/main.bpmn"),
            "<definitions/>",
        )
        .unwrap();
        fs::write(
            state.schematics.join("sales/Order/main.cmmn"),
            "<definitions/>",
        )
        .unwrap();
        let p = preview(&state, "one.bpmn", &["A"]).await;
        assert_eq!(p.targets[0].files, vec!["sales/Order/main.bpmn"]);
        commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        assert!(state.schematics.join("sales/Order/main.md").exists());
        assert!(
            state
                .schematics
                .join("sales/Order/Child/main.bpmn")
                .exists()
        );
        assert!(state.schematics.join("sales/Order/main.cmmn").exists());
        fs::write(state.schematics.join("one.bpmn"), caller("A")).unwrap();
        let p = preview(&state, "one.bpmn", &["A"]).await;
        assert!(!p.targets[0].exists);
    }
    #[tokio::test]
    async fn startup_rolls_back_an_interrupted_commit() {
        let (dir, state) = fixture();
        fs::write(state.schematics.join("one.bpmn"), caller("A")).unwrap();
        let p = preview(&state, "one.bpmn", &["A"]).await;
        let mut j = commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        j.phase = "prepared".into();
        save_json(&journal_path(&state, &j.id).unwrap(), &j)
            .await
            .unwrap();
        recover(dir.path()).unwrap();
        assert_eq!(
            fs::read_to_string(state.schematics.join("one.bpmn")).unwrap(),
            caller("A")
        );
        assert!(state.schematics.join("sales/Order/main.bpmn").exists());
    }
}

#[cfg(test)]
mod recovery_boundaries {
    use super::*;
    #[tokio::test]
    async fn every_partial_apply_boundary_rolls_back_on_restart() {
        for restoring in [false, true] {
            for completed in 0..=3 {
                let dir = tempfile::tempdir().unwrap();
                fs::create_dir_all(dir.path().join("schematics")).unwrap();
                fs::create_dir_all(dir.path().join(".ss")).unwrap();
                let state = AppState::new(dir.path()).unwrap();
                let before = BTreeMap::from([
                    ("main.cmmn".into(), Some("<definitions id=\"old\"/>".into())),
                    ("doc.md".into(), Some("# Original\n".into())),
                    ("@discovery".into(), None),
                ]);
                let after = BTreeMap::from([
                    ("main.cmmn".into(), Some("<definitions id=\"new\"/>".into())),
                    ("doc.md".into(), None),
                    ("@discovery".into(), Some("[]".into())),
                ]);
                apply_map(&state, if restoring { &after } else { &before })
                    .await
                    .unwrap();
                let partial: BTreeMap<_, _> = (if restoring { &before } else { &after })
                    .iter()
                    .take(completed)
                    .map(|(p, c)| (p.clone(), c.clone()))
                    .collect();
                let j = Journal {
                    id: "boundary".into(),
                    source: "main.cmmn".into(),
                    phase: if restoring { "restoring" } else { "prepared" }.into(),
                    archive: true,
                    before: before.clone(),
                    after: after.clone(),
                };
                save_json(&journal_path(&state, "boundary").unwrap(), &j)
                    .await
                    .unwrap();
                apply_map(&state, &partial).await.unwrap();
                recover(dir.path()).unwrap();
                assert!(matches_map(&state, if restoring { &after } else { &before }).unwrap());
            }
        }
    }
    #[cfg(unix)]
    #[test]
    fn archive_and_recovery_reject_symlink_escape() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("schematics")).unwrap();
        fs::create_dir_all(dir.path().join(".ss")).unwrap();
        symlink(outside.path(), dir.path().join(".ss/archives")).unwrap();
        assert!(AppState::new(dir.path()).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }
    #[test]
    fn legacy_names_nested_scope_and_malformed_xml_are_handled() {
        let r = references(
            "sales/Parent/main.bpmn",
            "<definitions><callActivity id=\"A\" ssw:name=\"Order\"/></definitions>",
        )
        .unwrap();
        assert_eq!(r[0].target, "sales/Order/main.bpmn");
        assert!(references("main.cmmn", "<definitions><case>").is_err());
        let r=references("main.cmmn","<definitions ssw:packageName=\"outer\"><case><casePlanModel ssw:architecturalName=\"inner\"><planItem id=\"P\" definitionRef=\"D\"/></casePlanModel><processTask id=\"D\" ssw:architecturalName=\"Order\"/></case></definitions>").unwrap();
        assert_eq!(r[0].target, "inner/Order/main.bpmn");
    }
}

#[cfg(test)]
mod archive_api_guards {
    use super::*;
    use tower::ServiceExt;
    #[tokio::test]
    async fn archived_files_cannot_be_recreated_by_stale_editor_or_composition_open() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("schematics/sales/Shared")).unwrap();
        fs::create_dir_all(dir.path().join(".ss")).unwrap();
        let state = AppState::new(dir.path()).unwrap();
        let caller = "<definitions><callActivity id=\"A\" ssw:architecturalName=\"sales.Shared\"/></definitions>";
        fs::write(state.schematics.join("caller.bpmn"), caller).unwrap();
        fs::write(
            state.schematics.join("sales/Shared/main.bpmn"),
            "<definitions/>",
        )
        .unwrap();
        let p = prepare(
            &state,
            Prepare {
                source: "caller.bpmn".into(),
                ids: vec!["A".into()],
            },
        )
        .unwrap();
        save_json(&store(&state).unwrap().join(format!("{}.json", p.id)), &p)
            .await
            .unwrap();
        commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        for (method, uri, body) in [
            (
                "PUT",
                "/api/file",
                serde_json::json!({"path":"sales/Shared/main.bpmn","content":"<definitions/>","revision":1,"expectedRevision":"missing"}),
            ),
            (
                "POST",
                "/api/files",
                serde_json::json!({"writes":[{"path":"sales/Shared/main.bpmn","content":"<definitions/>","expectedRevision":"missing"}]}),
            ),
            (
                "POST",
                "/api/compositions",
                serde_json::json!({"kind":"bpmn","qualified_name":"sales.Shared"}),
            ),
        ] {
            let response = app(state.clone())
                .oneshot(
                    axum::http::Request::builder()
                        .method(method)
                        .uri(uri)
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert!(
                !response.status().is_success(),
                "{uri} must reject recreation"
            );
            assert!(!state.schematics.join("sales/Shared/main.bpmn").exists());
        }
    }
    #[tokio::test]
    async fn mutually_referencing_selected_targets_are_archived_together() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("schematics/sales/First")).unwrap();
        fs::create_dir_all(dir.path().join("schematics/sales/Second")).unwrap();
        fs::create_dir_all(dir.path().join(".ss")).unwrap();
        let state = AppState::new(dir.path()).unwrap();
        let call = |id: &str, target: &str| {
            format!("<callActivity id=\"{id}\" ssw:architecturalName=\"sales.{target}\"/>")
        };
        fs::write(
            state.schematics.join("caller.bpmn"),
            format!(
                "<definitions>{}{}</definitions>",
                call("A", "First"),
                call("B", "Second")
            ),
        )
        .unwrap();
        fs::write(
            state.schematics.join("sales/First/main.bpmn"),
            format!("<definitions>{}</definitions>", call("Cycle1", "Second")),
        )
        .unwrap();
        fs::write(
            state.schematics.join("sales/Second/main.bpmn"),
            format!("<definitions>{}</definitions>", call("Cycle2", "First")),
        )
        .unwrap();
        let p = prepare(
            &state,
            Prepare {
                source: "caller.bpmn".into(),
                ids: vec!["A".into(), "B".into()],
            },
        )
        .unwrap();
        assert!(p.targets.iter().all(|t| t.archiveable));
        save_json(&store(&state).unwrap().join(format!("{}.json", p.id)), &p)
            .await
            .unwrap();
        commit(
            &state,
            Commit {
                id: p.id,
                xml: "<definitions/>".into(),
                archive: true,
            },
        )
        .await
        .unwrap();
        assert!(!state.schematics.join("sales/First/main.bpmn").exists());
        assert!(!state.schematics.join("sales/Second/main.bpmn").exists());
    }
}
