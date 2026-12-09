# Software Schematic

See [Model-driven AI development](docs/unified-project-daemon.md) for the goal → chat-approved design/tasks → concurrent background implementation workflow.

Software Schematic is a lightweight, project-local documentation and modeling
tool for software development. It installs a self-contained browser editor,
CMMN business context, BPMN design diagrams, Markdown documentation, and a
project-local MCP workflow beside the code that those documents describe. The High-thinking controller proposes small design changes for approval in chat. Low-thinking native subagents implement the current tasks in the background; `$build` and Play start the same execution loop. `$task` adds goal work outside the design.

Software Schematic is an open-source project owned by Cybling Labs, Inc.
Cybling Labs also makes the separate [cybling.ai](https://cybling.ai) platform;
using this project does not require cybling.ai.

## What it installs

Running `ss init` in an empty project creates:

```text
.ss/                 versioned runtime, browser assets, model, and notices
.codex/config.toml   project-scoped Software Schematic MCP registration
schematics/          CMMN/BPMN diagrams and Markdown documentation
AGENTS.md            managed model-driven development guidance
ssw / ssw.cmd        project-local macOS and Windows launchers
```

The installed application runs on an available loopback port. Browser code,
styles, fonts, diagram modelers, templates, and embeddings are local; no CDN or
package registry is needed at runtime. ONNX Runtime is loaded only by the
asynchronous Markdown embedding worker or explicit backfill command; graph and
MCP startup do not load it.

## Supported targets

- macOS 13 or newer on Apple Silicon and Intel
- Windows 10 or newer on x64

The installed executable does not require Rust or npm. MCP BPMN creation and
structural edits require Node.js 22.12 or newer on the service PATH for the bundled
`bpmn-auto-layout` engine.
Building from source requires a current stable Rust toolchain, Node.js 24 or
newer, and npm.
On macOS, install ONNX Runtime with `brew install onnxruntime` to generate
Markdown embeddings. Windows users provide `onnxruntime.dll` beside the
installed `.ss\bin\ss.exe` for embedding generation.

## Install a release

Download the [latest stable release](https://github.com/hs-cybling-ai/software-schematic/releases/latest),
or select a pinned version from [all releases](https://github.com/hs-cybling-ai/software-schematic/releases).

| Platform | Release archive |
| --- | --- |
| Apple Silicon macOS | `software-schematic-vVERSION-aarch64-apple-darwin.tar.gz` |
| Intel macOS | `software-schematic-vVERSION-x86_64-apple-darwin.tar.gz` |
| Windows x64 | `software-schematic-vVERSION-x86_64-pc-windows-msvc.zip` |

Download the matching archive and `SHA256SUMS` from the same release. On macOS,
replace `VERSION` with the downloaded release version, then verify, extract,
and initialize a project with:

```sh
shasum -a 256 -c SHA256SUMS --ignore-missing
tar -xzf software-schematic-vVERSION-aarch64-apple-darwin.tar.gz
cd software-schematic-vVERSION-aarch64-apple-darwin
./ss init /path/to/project
cd /path/to/project
./ssw
```

Replace the target name for an Intel Mac. On Windows PowerShell, verify the
published digest, extract, initialize, and launch with:

```powershell
(Get-FileHash .\software-schematic-vVERSION-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash
Expand-Archive .\software-schematic-vVERSION-x86_64-pc-windows-msvc.zip
.\software-schematic-vVERSION-x86_64-pc-windows-msvc\software-schematic-vVERSION-x86_64-pc-windows-msvc\ss.exe init C:\path\to\project
Set-Location C:\path\to\project
.\ssw.cmd
```

Compare the PowerShell digest with the matching line in `SHA256SUMS`. With the
[GitHub CLI](https://cli.github.com/) installed, verify that an archive was
built by this repository's GitHub Actions workflow:

```sh
gh attestation verify software-schematic-vVERSION-TARGET.EXT \
  --repo hs-cybling-ai/software-schematic
```

Release binaries are not currently signed or notarized. macOS Gatekeeper or
Windows SmartScreen may therefore request confirmation before first use.
Checksums and GitHub attestations verify integrity and build provenance but do
not replace platform code signing.

`ss init` creates project-local launchers and does not modify a system-wide
installation. Run `./ssw` or `.\ssw.cmd` from the initialized project whenever
you want to open Software Schematic. If Codex or Claude Code is installed, the
editor uses it after its normal account sign-in; choose or inspect the provider
with `./ssw auth login` and `./ssw auth status` (use `ssw.cmd` on Windows).
Generating or backfilling embeddings requires native ONNX Runtime as described
under Supported targets, but editing diagrams and text-based MCP retrieval do
not. Build from source if no archive matches the system or the release needs to
be audited locally.

## Build and verify from source

Run the canonical verification workflow from the repository root:

```sh
./scripts/verify-release.sh
```

For a release candidate, verify an isolated export containing only tracked and
new candidate source files:

```sh
./scripts/verify-release.sh --clean-export
```

The workflow installs exact web dependencies from
`software-schematic-web/package-lock.json`, runs web and Rust tests, rebuilds
the embedded production web bundle, builds the release CLI, validates OpenSpec,
checks repository scope and required assets/notices, and smoke-tests `init` and
non-destructive `update` in temporary projects.

Individual development commands are:

```sh
npm ci --prefix software-schematic-web
npm test --prefix software-schematic-web
npm run build --prefix software-schematic-web
cargo fmt --manifest-path software-schematic-cli/Cargo.toml --check
cargo test --manifest-path software-schematic-cli/Cargo.toml
cargo build --release --manifest-path software-schematic-cli/Cargo.toml
openspec validate --all
```

The web build writes hashed production files to
`software-schematic-cli/assets/web/`. Those generated assets are committed
because the Rust release embeds them to produce an offline executable.

## Install into a project

After building, initialize a new project:

```sh
./software-schematic-cli/target/release/ss init /path/to/project
cd /path/to/project
./ssw
```

On Windows, use the matching `ss.exe` and run `ssw.cmd`. Initialization refuses
to overwrite existing `.ss`, `schematics`, or wrapper paths.

To refresh an existing compatible installation while preserving authored
diagrams, Markdown, unrelated Codex configuration, and unrelated `AGENTS.md`
content:

```sh
./ssw update
```

## Modeling workflow

`schematics/main.cmmn` is the project anchor for domain context, actors, needs,
business services, and links to BPMN designs. Named CMMN Process Tasks open
reusable BPMN compositions. Every supported node or edge can carry a stable
ID, label, architectural Name, Implementation Status, and ID-bound Markdown.

The browser editor saves complete CMMN/BPMN XML and Markdown automatically.
Markdown vectors are stored in a reserved generated header hidden by the editor;
`./ssw embeddings` backfills missing or stale headers. A
successful save queues a path-aware background refresh with a running project
MCP, which atomically publishes a complete graph rooted at `main.cmmn` when the
refresh is ready. Unreachable diagrams are excluded, and stale connections to
deleted elements are skipped with warnings rather than blocking the refresh.

Each controller chat has a goal and one live task queue in `.ss/workflows/sessions.grafeo`. Approve design changes in chat as an outline of node names and specific behavior changes. Approval saves the BPMN/Markdown without requiring web-app interaction. Systems are BPMN pools; goal tasks such as deploying rustFS do not need invented design nodes.

`build` launches Low-thinking native background agents, exactly like Play. The design/controller uses High thinking. Stop requests a session-wide cooperative stop. Open/green nodes are evaluated, in-progress/orange nodes have executing tasks, and closed/white nodes are satisfied or excluded until updated. Task identity is node plus scope of change; valid work survives edits and invalid work is removed automatically. There are no individual task on/off controls or executable plan versions.

See [AI diagram assistance](docs/ai-diagram-assistant.md),
[scoped process naming](docs/scoped-process-naming.md), and
[project-local schematic MCP](docs/software-schematic-mcp.md) for detailed use.

## Codex and MCP

Initialization adds a project-scoped native HTTP MCP entry. Run `./ssw` once to
start the detached project-wide service; every thread connects directly to it
without a stdio bridge. It stays available until `./ssw stop`. Trust or activate the
repository configuration in Codex and start a fresh task if registration has
just changed. Verify the project identity with `get_project_model` before using
graph context for development.

Graph queries remain read-only. Typed chat design tools preview/apply authorized changes with document revisions, while live session tools coordinate tasks, workers, questions, and results. Native host agents write source through their normal tools. The workflow implements exactly the design or an explicit goal task, with minimal documentation and focused checks.

## Project layout

- `software-schematic-cli/` — Rust CLI, server, graph/MCP, tests, templates,
  embedded production bundle, and model assets.
- `software-schematic-web/` — browser editor source, tests, and pinned npm graph.
- `docs/` — focused operating and architecture documentation.
- `openspec/` — current normative specifications and active change artifacts.
- `scripts/` — release verification entry point.

The retained-file rationale and publication gates are documented in
[repository scope](docs/repository-scope.md).
Maintainers publish binaries using the [release procedure](docs/releases.md).

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) before changing source, generated assets,
dependencies, or specifications. Report vulnerabilities using the private
process in [SECURITY.md](SECURITY.md), not a public issue.

## License

Original Software Schematic work is copyright 2026 Cybling Labs, Inc. and is
licensed under the [Apache License 2.0](LICENSE). Third-party components remain
under their own terms; see [NOTICE](NOTICE) and
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

The Apache License does not grant rights to Cybling Labs, Cybling,
Software Schematic, or cybling.ai trademarks beyond customary attribution.

## Removing subprocess and package references

Deleting a subprocess reference, Process Task, or package Case Task opens a confirmation for the whole selection. **Remove reference only** keeps its files; **Remove reference and archive unused content** also archives the occurrence's exclusively owned documentation and any target with no remaining callers. The prompt lists other callers, whose shared diagrams and documentation are retained. Inline subprocesses without an external target keep ordinary modeler deletion behavior.

Removed package links stay removed after reopening the app, even when you keep their files. **Diagrams and archives** lets you open retained diagrams, explicitly **Show package link** again, or **Restore removal**. Archives preserve original content under `.ss/archives/`, outside active schematic discovery. No permanent deletion or recursive package-folder cleanup is performed. Mixed CMMN/BPMN folders retain ambiguous shared Markdown and independent descendants.

Use **Undo**/**Redo** (or Command/Ctrl+Z and Shift+Command/Ctrl+Z) to reverse or repeat a removal. Redo refreshes the confirmation. Restoration refuses to overwrite newer files; preserve those edits and reconcile before retrying. If a save response is uncertain, the same removal identity is retried, and the editor asks you to reload if the result remains uncertain. Interrupted archive transactions recover on startup. Software updates preserve archives and intentional package-link suppression. Links regenerated by older versions must be removed once after upgrading; historical intent cannot be inferred.

Live sessions are saved per chat; old plan records remain read-only history. Known managed guidance is replaced with backups during update. Native host execution capabilities are required to launch background agents; the daemon reports unavailable workers rather than fabricating progress.
