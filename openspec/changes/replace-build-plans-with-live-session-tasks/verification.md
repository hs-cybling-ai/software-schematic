# Local implementation verification

The live runtime and selected-node Build tab are implemented locally. No deployment to platform-cybling-ai was performed.

- Rust: 185 library tests and 2 MCP wrapper integration tests passed.
- Web: 161 tests across 13 files passed; bundled assets rebuilt successfully.
- OpenSpec strict validation and git diff whitespace checks passed.
- Actual native Codex execution: two independent Low-thinking workers wrote alpha.py and beta.py concurrently. A durable controller question released its task, was answered through the shared session interface, and execution resumed. Focused Python assertions passed.
- Actual BPMN execution: two open nodes in a named system pool were evaluated, generated focused implementation tasks, executed concurrently, and closed automatically after completion. Both resulting Python functions passed their assertions.
- A further actual BPMN run changed Alpha Markdown while code was executing, implemented the revised greeting while unrelated work continued, then reopened Alpha with a formatting-only edit. Evaluation added no new implementation task and both nodes closed. Result: `/private/tmp/ssw-live-edit-smoke-ed9cusrn/result.json`.
- Source/transport tests cover valid-scope retention during edits, invalid/stale result rejection without stopping unrelated tasks, node removal, headless chat-approved design updates, system configuration context, no-work closure, restart recovery, and rendered BPMN output without browser registration.
- Selected-node UI tests verify green pending work, orange actual execution, white no current tasks, and absence of individual execution switches.

Native run result files:

- `/private/tmp/ssw-native-smoke-w2mmlu_f/result.json`
- `/private/tmp/ssw-node-smoke-84hp345o/result.json`

Controller answers in these automated runs used the same authenticated session operations used by the host adapter. They were not an actual phone-app or Dot interaction. Remote Codex acceptance is not required for completion, per developer direction. Local native runs and runtime/transport/UI checks complete implementation verification. No actual phone-app or Dot interaction or deployment is claimed.

Rollout uses the newly built `ss update --project /path/to/platform-cybling-ai --clear-build-plans`, which stops the old daemon before backing up and removing legacy plans from active discovery. Rollback instructions are in docs/unified-project-daemon.md and require stopping workers and restoring matching runtime, guidance, diagram backups, and workflow snapshot together.
