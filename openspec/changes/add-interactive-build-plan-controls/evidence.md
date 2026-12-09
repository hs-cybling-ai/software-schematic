# Implementation verification

- `cargo test --offline --manifest-path software-schematic-cli/Cargo.toml --lib -- --test-threads=1`: 142 passed. Reduced concurrency avoids disk pressure from tests that copy the packaged runtime into temporary projects.
- `npm test --prefix software-schematic-web`: 132 passed across 11 files.
- `npm run build --prefix software-schematic-web`: passed; packaged editor assets regenerated. Existing Vite large-chunk advisory remains.
- `cargo build --offline --manifest-path software-schematic-cli/Cargo.toml`: passed after clearing generated Rust object/cache files from this session; no authored files were removed.
- `cargo fmt --manifest-path software-schematic-cli/Cargo.toml -- --check`: passed.
- `openspec validate add-interactive-build-plan-controls --strict`: passed.

Runtime coverage includes graph-backed migration and restart recovery, compare-and-swap command conflicts across HTTP and MCP, authentication, scope checks across graph refresh, legacy adapter rejection, pause acknowledgment, disabled prerequisites/active checkpointing, protected-node permission preservation, task questions and answer acknowledgment, failed baseline refusal, verified MVP results, and graph-write failure without partial control acknowledgment. Existing sequential multi-item build and contract-publication tests remain passing.

Web coverage includes exact nested node citations, unresolved targets, CMMN definitions resolving only through unique rendered occurrences, shared viewbox centering, disabled/completed/blocked/disconnected presentation, independent toggles/navigation, answer draft focus during polling, and safe text rendering.

Browser verification used a disposable initialized local project with a CMMN checkout model. Verified plan creation, durable pause/resume, task enable/disable (including keyboard Space), navigation to the exact rendered CMMN task and centering, and panel layout at default desktop and 640px width. Restored the default viewport afterward. Screenshot: `/Users/harlan/.codex/visualizations/2026/10/31/01a1925e-17d2-7592-bc86-125792d60089/build-plan-preview.jpg`.

Controls depend on cooperative build adapters and do not interrupt an already-running external tool or sandbox filesystem edits. Existing projects must refresh recognized managed adapters (`ss update`); locally customized adapters are preserved with upgrade guidance. Questions and answers do not grant scope expansion or protected-node modification authority.
