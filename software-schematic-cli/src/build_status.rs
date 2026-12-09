//! Narrow, server-owned completion metadata edits. Never rewrites diagram behavior/layout.
use crate::{Error, Result};
use quick_xml::{
    Reader, Writer,
    events::{BytesStart, Event},
};

pub(crate) fn advance_status(xml: &str, source_id: &str, from: &str, to: &str) -> Result<String> {
    if !matches!((from, to), ("new", "modify") | ("modify", "locked"))
        && !(matches!(from, "open" | "closed" | "in-progress")
            && matches!(to, "open" | "closed" | "in-progress"))
    {
        return Err(Error::Message(
            "invalid completion status transition".into(),
        ));
    }
    let mut reader = Reader::from_str(xml);
    let mut replacement = None;
    loop {
        let start = reader.buffer_position() as usize;
        let event = reader
            .read_event()
            .map_err(|e| Error::Message(e.to_string()))?;
        let end = reader.buffer_position() as usize;
        let (tag, empty) = match event {
            Event::Start(tag) => (tag, false),
            Event::Empty(tag) => (tag, true),
            Event::Eof => break,
            _ => continue,
        };
        let attrs = tag
            .attributes()
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| Error::Message(e.to_string()))?;
        let id = attrs
            .iter()
            .find(|a| a.key.as_ref() == b"id")
            .map(|a| a.unescape_value().map(|v| v.into_owned()))
            .transpose()
            .map_err(|e| Error::Message(e.to_string()))?;
        if id.as_deref() != Some(source_id) {
            continue;
        }
        if replacement.is_some() {
            return Err(Error::Message("completion target ID is ambiguous".into()));
        }
        let status = attrs.iter().find(|a| {
            a.key.as_ref().rsplit(|b| *b == b':').next() == Some(b"implementationStatus".as_slice())
        });
        let value = status
            .map(|a| a.unescape_value().map(|v| v.into_owned()))
            .transpose()
            .map_err(|e| Error::Message(e.to_string()))?;
        if value.as_deref().is_some_and(|s| s != from && s != to) {
            return Err(Error::Message(
                "diagram status changed independently; completion did not overwrite it".into(),
            ));
        }
        let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
        let mut updated = BytesStart::new(name);
        for attr in &attrs {
            if Some(attr.key) == status.map(|a| a.key) {
                updated.push_attribute((std::str::from_utf8(attr.key.as_ref()).unwrap(), to));
            } else {
                updated.push_attribute(attr.clone());
            }
        }
        if status.is_none() {
            // An effective CMMN status may be inherited from a definition. Override only this node.
            let mut prefix = "sswCompletion".to_owned();
            while xml.contains(&format!("xmlns:{prefix}=")) {
                prefix.push('x');
            }
            let uri = if name_is_cmmn(xml) {
                "https://software-schematic.dev/schema/cmmn"
            } else {
                "https://software-schematic.dev/schema/bpmn"
            };
            updated.push_attribute((format!("xmlns:{prefix}").as_str(), uri));
            updated.push_attribute((format!("{prefix}:implementationStatus").as_str(), to));
        }
        let mut writer = Writer::new(Vec::new());
        writer
            .write_event(if empty {
                Event::Empty(updated)
            } else {
                Event::Start(updated)
            })
            .map_err(Error::Io)?;
        replacement = Some((
            start,
            end,
            String::from_utf8(writer.into_inner()).map_err(|e| Error::Message(e.to_string()))?,
        ));
    }
    let (start, end, tag) = replacement
        .ok_or_else(|| Error::Message("completion target is missing from diagram".into()))?;
    let mut result = xml.to_owned();
    result.replace_range(start..end, &tag);
    Ok(result)
}

fn name_is_cmmn(xml: &str) -> bool {
    xml.contains("CMMN") || xml.contains("cmmn:")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advances_only_exact_target_once_and_preserves_layout() {
        let xml = "<root xmlns:s='schema'><task id='A' s:implementationStatus='new' name='Gas'/><task id='B' s:implementationStatus='modify'/><layout x='22'/></root>";
        let next = advance_status(xml, "A", "new", "modify").unwrap();
        assert!(next.contains("s:implementationStatus=\"modify\""));
        assert!(next.contains("<task id='B' s:implementationStatus='modify'/><layout x='22'/>"));
        assert_eq!(advance_status(&next, "A", "new", "modify").unwrap(), next);
        assert!(advance_status(&next, "A", "new", "locked").is_err());
    }
    #[test]
    fn locks_modified_nodes_but_rejects_external_changes_or_ambiguous_ids() {
        assert!(
            advance_status(
                "<task id='A' implementationStatus='modify'/>",
                "A",
                "modify",
                "locked"
            )
            .unwrap()
            .contains("locked")
        );
        assert!(
            advance_status(
                "<task id='A' implementationStatus='open'/>",
                "A",
                "new",
                "modify"
            )
            .is_err()
        );
        assert!(
            advance_status(
                "<root><task id='A'/><task id='A'/></root>",
                "A",
                "new",
                "modify"
            )
            .is_err()
        );
        assert!(advance_status("<root/>", "A", "new", "modify").is_err());
    }
    #[test]
    fn inherited_status_gets_node_override_without_editing_definition() {
        let xml = "<cmmn:definitions xmlns:cmmn='cmmn' xmlns:s='schema'><cmmn:planItem id='A' definitionRef='D'/><cmmn:task id='D' s:implementationStatus='modify'/></cmmn:definitions>";
        let next = advance_status(xml, "A", "modify", "locked").unwrap();
        assert!(next.contains("sswCompletion:implementationStatus=\"locked\""));
        assert!(next.contains("<cmmn:task id='D' s:implementationStatus='modify'/>"));
    }
}

/// One-time conversion: legacy open was context-only, live open means evaluate.
pub(crate) fn migrate_lifecycle(project: &std::path::Path) -> Result<()> {
    const MARKER: &str = "<!-- software-schematic-lifecycle:live-1 -->";
    for entry in walkdir::WalkDir::new(project.join("schematics")).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file()
            || !matches!(
                entry.path().extension().and_then(|e| e.to_str()),
                Some("bpmn" | "cmmn")
            )
        {
            continue;
        }
        let xml = std::fs::read_to_string(entry.path())?;
        if !xml.contains("implementationStatus") {
            continue;
        }
        if xml.contains("lifecycleVersion=\"live-1\"") || xml.contains("lifecycleVersion='live-1'")
        {
            continue;
        }
        let backup = project.join(".ss/workflows/status-migration").join(
            entry
                .path()
                .strip_prefix(project.join("schematics"))
                .unwrap(),
        );
        if !backup.exists() {
            std::fs::create_dir_all(backup.parent().unwrap())?;
            std::fs::write(&backup, &xml)?;
        }
        let mut reader = Reader::from_str(&xml);
        let mut replacements = Vec::new();
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader
                .read_event()
                .map_err(|e| Error::Message(e.to_string()))?;
            let end = reader.buffer_position() as usize;
            let (tag, empty) = match event {
                Event::Start(t) => (t, false),
                Event::Empty(t) => (t, true),
                Event::Eof => break,
                _ => continue,
            };
            let attrs = tag
                .attributes()
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| Error::Message(e.to_string()))?;
            if !attrs.iter().any(|a| {
                a.key.as_ref().rsplit(|b| *b == b':').next()
                    == Some(b"implementationStatus".as_slice())
            }) {
                continue;
            }
            let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
            let mut updated = BytesStart::new(name);
            for a in attrs {
                if a.key.as_ref().rsplit(|b| *b == b':').next()
                    == Some(b"implementationStatus".as_slice())
                {
                    let value = a
                        .unescape_value()
                        .map_err(|e| Error::Message(e.to_string()))?;
                    let status = if matches!(value.as_ref(), "new" | "modify") {
                        "open"
                    } else {
                        "closed"
                    };
                    updated.push_attribute((std::str::from_utf8(a.key.as_ref()).unwrap(), status));
                } else {
                    updated.push_attribute(a);
                }
            }
            let mut writer = Writer::new(Vec::new());
            writer
                .write_event(if empty {
                    Event::Empty(updated)
                } else {
                    Event::Start(updated)
                })
                .map_err(Error::Io)?;
            replacements.push((
                start,
                end,
                String::from_utf8(writer.into_inner())
                    .map_err(|e| Error::Message(e.to_string()))?,
            ));
        }
        let mut next = xml.clone();
        for (start, end, tag) in replacements.into_iter().rev() {
            next.replace_range(start..end, &tag);
        }
        let mut reader = Reader::from_str(&next);
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader
                .read_event()
                .map_err(|e| Error::Message(e.to_string()))?;
            let end = reader.buffer_position() as usize;
            let tag = match event {
                Event::Start(t) => t,
                Event::Eof => break,
                _ => continue,
            };
            let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
            if name.rsplit(':').next() != Some("definitions") {
                continue;
            }
            let mut updated = BytesStart::new(name);
            for attr in tag.attributes() {
                updated.push_attribute(attr.map_err(|e| Error::Message(e.to_string()))?);
            }
            updated.push_attribute((
                "xmlns:sswLifecycle",
                if entry.path().extension().and_then(|v| v.to_str()) == Some("cmmn") {
                    "https://software-schematic.dev/schema/cmmn"
                } else {
                    "https://software-schematic.dev/schema/bpmn"
                },
            ));
            updated.push_attribute(("sswLifecycle:lifecycleVersion", "live-1"));
            let mut writer = Writer::new(Vec::new());
            writer
                .write_event(Event::Start(updated))
                .map_err(Error::Io)?;
            next.replace_range(start..end, &String::from_utf8(writer.into_inner()).unwrap());
            break;
        }
        // A comment after the declaration is valid XML and does not affect model semantics.
        let at = if next.starts_with("<?xml") {
            next.find("?>").map_or(0, |i| i + 2)
        } else {
            0
        };
        next.insert_str(at, MARKER);
        let mut temporary = tempfile::NamedTempFile::new_in(entry.path().parent().unwrap())?;
        use std::io::Write;
        temporary.write_all(next.as_bytes())?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(entry.path())
            .map_err(|e| Error::Io(e.error))?;
    }
    Ok(())
}
