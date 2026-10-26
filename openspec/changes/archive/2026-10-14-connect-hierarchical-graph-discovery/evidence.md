# Implementation verification

- Rust library: `cargo test --manifest-path software-schematic-cli/Cargo.toml --lib -- --test-threads=1` — 118 passed.
- MCP wrapper: `cargo test --manifest-path software-schematic-cli/Cargo.toml --test mcp_wrapper` — 2 passed with localhost access outside the sandbox.
- Web: `npm test --prefix software-schematic-web` — 104 passed across 8 files.
- Formatting: `cargo fmt --manifest-path software-schematic-cli/Cargo.toml --check` — passed.
- OpenSpec: `openspec validate connect-hierarchical-graph-discovery --strict` — passed.
- Release CLI: `cargo build --release --manifest-path software-schematic-cli/Cargo.toml` — passed.
- Clippy completes with five existing warnings in `assistant.rs`, `magic_api.rs`, and `magic_groups.rs`; those unrelated changes were preserved. Strict `-D warnings` therefore does not pass repository-wide.

The hierarchy fixture exercises a CMMN root, nested storage and sibling packages, a marketd Process Task occurrence, its BPMN service design, a shared exploded Index process, an inline subprocess, a reference cycle, and locked context. Both natural plan intent and development-scope resolution select the storage service. Runtime Play and conversational planning produce the same immutable plan and focused build context. Eligible Index descendants appear once; sibling service and locked implementation targets are excluded.

Name-vector verification covers undocumented nodes, owner-bound persisted artifacts, native Grafeo retrieval, stale owner/input handling, no synthetic Markdown files, separate readiness, name-only artifact publication without source-revision changes, asynchronous backfill, surfaced derivation failures, latest durable owner rechecks under the shared document write lock, and refresh/full-load equivalence after rename and composition retargeting. Native bundled-model inference also produces finite 384-dimensional vectors. Persisted description vectors now map to graph chunk URNs correctly.

The design was refined during implementation to preserve named, not-yet-created composition anchors. They remain discoverable with an explicit target diagnostic; no reference edge or absent process contract is invented. Existing malformed/escaping targets and invalid containment still fail publication. Updated spec deltas document that exception to atomic validation.

An initial wrapper smoke test was blocked by the sandbox's localhost restriction; it passed with the required permission. A parallel library run exhausted available disk space while copying temporary runtimes; removing the temporary diagnostic project and running the library suite serially produced a clean pass.
