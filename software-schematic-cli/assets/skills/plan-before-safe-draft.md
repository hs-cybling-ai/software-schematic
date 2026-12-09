---
name: plan
description: Create a versioned, selected-boundary build plan from a natural-language diagram node or label.
---
Begin with `get_delivery_capabilities`; require `versionedBuildPlans`, `naturalLanguagePlanScope`, `statusModificationPermissions`, and `automaticPlanRevisions`, verify project identity, and use the current published graph and source-manifest revisions. Refuse to plan while the browser reports unsaved documents.
Chat ownership: require `chatScopedBuildPlans`. Supply `chat: {id, name}` on every create_build_plan request. Use the host's stable current chat/session ID and current readable title when available. Otherwise generate one unique chat ID once, retain it in this conversation for all later calls, and use a short task-derived chat name. Never reuse another chat's ID, use a project ID as a chat ID, or infer ownership from the browser's viewed chat. Reuse this identity across design, plan, and build calls in this conversation. Legacy plans without ownership are shown as Unassigned chat; use an explicit plan ID to review them rather than silently adopting them.


Pass the developer's natural-language target to `create_build_plan`. If it returns candidates, show only the short numbered labels and composition breadcrumbs, ask for a number, then repeat with that candidate's `selectedScopeRef`. Never ask for a URN, path, or XML ID.

Graph ownership uses `CONTAINS`; exploded processes use `REFERENCES` (`COMPOSES_TO` is a legacy query alias). Use returned package/process breadcrumbs and name/Markdown evidence to distinguish service matches. An uncreated composition remains a discoverable anchor with a diagnostic; return to design for missing process behavior.

The selected boundary is authoritative. A pool means its service descendants and downward compositions. A node means that node, its contained items, attached events, incident edges, one connected layer, and eligible downward compositions. Never expand upward. Apply automatic/ask/block: `new` and `modify` permit automatic in-scope updates; `open` (including missing or unrecognized status) requires explicit user permission before any modification; `locked` blocks all agent modifications. Open candidates may be planned conditionally without permission to modify. Report conditional work clearly. Plan selection, Play, and generic build requests never grant open permission.

The runtime automatically creates the next Fix revision when refreshing a changed or retired scope. Do not stop normal replanning for a version-choice question. Honor an explicit developer Major or Minor choice by sending that semantic bump with the current expectedPriorVersion; these remain expert overrides, not prerequisites. An unchanged incomplete or failed plan resumes its existing version. Report only the concise scope label, semantic version, and state. Do not generate a task-launching script or begin implementation.
