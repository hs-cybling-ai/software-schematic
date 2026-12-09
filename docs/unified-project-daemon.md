# Model-driven AI development

The loop is: goal → small chat-approved design changes or goal tasks → concurrent native background agents → working code.

The project daemon owns the saved graph and one durable task queue per controller chat. Design/controller thinking is High; implementation subagents use Low thinking. Native Codex and Dot capabilities provide execution and state sharing, including ordinary remote/phone chat use.

Use `design` to propose a named-node outline of specific scope changes. Approve in chat to update saved diagrams and minimal Markdown. Use `task` for work outside the design that serves the goal, such as deploying rustFS. Represent systems as BPMN pools.

`build` and Play both request execution on the current queue. The connected host launches native background workers and returns control to the design conversation. Play shows Stop while workers run. Stop prevents new claims and requests cooperative termination; it cannot claim an already-running native command has stopped.

Nodes are green/open for evaluation, orange/in-progress while their tasks execute, and white/closed when satisfied or excluded. Saved design edits reopen affected nodes automatically. Task identity is node plus scope of change; valid tasks survive edits, invalid scopes are removed, and missing scopes are added. Goal tasks instead use goal/session plus scope of change. No per-task execution switches or whole-design validation gates are involved.

The runtime persists tasks, attempts, questions, and concise evidence in `.ss/workflows/sessions.grafeo`. Historical plan revisions remain read-only in `builds.grafeo`; they never select current work. Lifecycle migration backs up original diagram files in `.ss/workflows/status-migration/` and maps legacy new/modify to open and legacy context-only open/locked to closed.

Rollback: stop native workers, stop the daemon, and restore the matching pre-upgrade runtime, managed guidance backups, original diagram status backups, and workflow snapshot together. Do not run old and live writers against the same project.

For an existing project runtime repair, back up `.ss/workflows`, keep execution paused, and run the newly built binary with `ss update --project /path/to/project` before restarting. Do not use `--clear-build-plans` for a repair: existing task identities, completed evidence, questions, and historical plans must be preserved. Resume the same controller session through `execute(true)` after verifying the replacement runner.

The Build tab follows the selected node: green shows queued work, orange shows actual executing tasks, and white shows no current tasks. All tasks returns to the session overview. Installed native CLI workers receive one focused task; the runtime handles claims and results so coding does not require queue-tool approvals.

Native workers write progress to `.ss/run/build-workers/<worker>.stdout.jsonl`, with stderr and the structured result alongside it. SSW tails complete event records without a stdout pipe or reader thread; a paused, dropped, or slow progress reader cannot break the worker's stdout. Partial records are retained until complete. Unexpected runner exits or unreadable results halt new dispatch until an explicit execution request; resuming retries infrastructure failures without clearing their history or unblocking unanswered design questions.

Local UI, runtime HTTP, and MCP connections require no authentication. Both listeners bind to loopback. The browser can open the bare local URL and discovers project/generation from runtime health; optional identity checks prevent stale project routing. MCP begins its protocol handshake immediately without a token exchange. Cold graph/workflow loading has a bounded 180-second discovery window, and synchronous loading/reconciliation runs off the I/O workers.

Run `./ssw` once to start the detached project-wide service. Later invocations reuse it. Project threads connect directly to its stable native Streamable HTTP MCP URL, without a stdio bridge or login service. Browser/terminal closure and idle periods do not stop it; `./ssw stop` does. The generated project registration requires a live MCP connection and automatically approves Schematic tools.
