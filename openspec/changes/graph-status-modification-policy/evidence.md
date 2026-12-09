# Verification evidence

- `cargo test --manifest-path software-schematic-cli/Cargo.toml`: 133 library tests passed; binary target passed. The localhost MCP wrapper integration test could not start its temporary daemon in the sandbox.
- `cargo test --manifest-path software-schematic-cli/Cargo.toml --test mcp_wrapper` with local daemon access: both integration tests passed.
- `npm test` in software-schematic-web: 125 tests passed across 10 files.
- `npm run build` in software-schematic-web: passed and regenerated the packaged web assets. Vite reported its existing large-chunk advisory.
- `cargo fmt --manifest-path software-schematic-cli/Cargo.toml --check`: passed.
- `git diff --check`: passed.
- `openspec validate graph-status-modification-policy --strict`: passed.

The permission regression tests verify that open modifications cannot report successful changed-path evidence or publish generated contracts before approval; requests release claims so independent automatic work can proceed; denied work remains incomplete; locked and out-of-scope affected references are rejected; approved decisions survive restart; expanded modifications require a new request; mismatched, missing, repeated, and stale decisions grant no additional authority. Existing scope-change tests exercise runtime invalidation. Scope resolution separates automatic authorization from permission-required open candidates, including read-only implementation context. Adapter tests cover both hosts, prior managed versions, and customized-file preservation. Editor tests verify permission text for default and invalid statuses without changing colors or persisted values.

The policy version participates in the selected scope fingerprint, so pre-policy active plans must be recreated/revalidated through the normal semantic-version flow. Legacy records deserialize without approval authority.

Runtime checks guard plan protocol actions and decision evidence; arbitrary host filesystem writes remain governed by the generated skills' pre-edit checks, rather than an operating-system write sandbox.
