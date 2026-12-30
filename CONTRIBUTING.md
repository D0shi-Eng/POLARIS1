# Contributing to POLARIS

**English** · [العربية](CONTRIBUTING.ar.md)

Thank you for helping. POLARIS gives AI agents real power on a user's computer, so changes are held to
a few firm rules; the rest is ordinary good engineering.

## Ground rules

1. **One gateway.** Agents, skills, connectors and MCP servers never touch the system directly. Every
   tool call passes the capability, policy, budget and approval checks in the tool gateway (`p04`).
   A change must not add a path around it.
2. **Contracts first.** Every IPC message is validated against a JSON Schema on both sides. A new
   operation needs a request and result schema, a registry record, envelope bindings, and positive
   and negative contract tests (see how `conversation.compact` was added).
3. **Data is never an instruction.** File contents, web pages, tool output, MCP output and messages
   from other agents stay marked as untrusted and cannot grant tools or approvals.
4. **Evidence over claims.** Figures in code, docs and PRs are measured, and say how. Estimates say they
   are estimates. Tests that use fixtures say so.
5. **No weakened tests.** Do not skip, loosen or delete a test to get a green build. If a test is
   wrong, explain why in the change that fixes it.
6. **Comments in Arabic, identifiers in English.** Follow the style of the surrounding code. User-facing
   text lives in the localization catalogs, in both `*-en.ts` and `*-ar.ts`.
7. **Small, focused modules.** No new god files or god services; put a feature in its own module and
   keep the shared ones thin.

## Development setup

Windows 11 x64 is the product target. The host core, contracts and renderer also build and test on
Linux and macOS, which is enough for most changes; the sandbox, browser and desktop integration need
Windows.

| Tool | Version |
|---|---|
| Rust | 1.89 or newer (MSVC target on Windows) |
| Node.js | 22.22.2 or newer (CI uses 24) |
| Visual Studio Build Tools 2022 | "Desktop development with C++" (Windows only) |

```bash
# contracts: schemas, generated types and contract tests
cd contracts && npm ci && npm run verify

# renderer: generate the contract bundle, typecheck, build and test
cd desktop/renderer && npm ci && npm run verify

# host: lint and test (on Linux, leave out the Tauri shell)
cd desktop/host
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # Windows
cargo test --workspace --exclude polaris-host   # Linux or macOS
```

The release executable is built on Windows only:

```powershell
cd desktop/renderer; npm run build
cd ../host; cargo build --release -p polaris-host --features custom-protocol
```

Tests that need a real model, a local embedding server or a public network are marked `#[ignore]`
with the reason; run them explicitly when you have that setup.

### Runtime switches

Configuration is done in the application (providers, models, budgets, connectors). Credentials are
kept in the Windows Credential Manager, never in files or environment variables. A few environment
variables exist for measurement and testing only:

| Variable | Effect |
|---|---|
| `POLARIS_IMPLICIT_ROUTE=0` | Turns off the implicit "do it directly" routing decision (on by default). |
| `POLARIS_DELIVERABLE_FACTS=1` | Adds measured file facts to delegation results (off by default). |
| `POLARIS_REWRITE_NOTE=1` | Adds a host note on identical or repeated writes (off by default). |
| `POLARIS_LOCALE` | Overrides the system language POLARIS starts in (for example `ar` or `en`). |

## Making a change

1. Open an issue for anything larger than a small fix, so the approach can be agreed first.
2. Branch from `develop`. Keep commits focused, with messages that say what changed and why.
3. Add or update tests with the change: unit tests next to the code, integration tests in
   `desktop/host/core/tests`, UI tests in `desktop/renderer/tests`.
4. Run the commands above. CI runs them again on Windows, together with gitleaks, a repository secret
   scan and dependency audits.
5. Update `CHANGELOG.md` and the docs (English and Arabic) for user-visible changes.
6. Open a pull request against `develop` and fill in the template.

### Dependency updates

Dependabot opens weekly, grouped pull requests for Cargo, both npm projects and GitHub Actions; security
updates are never blocked by the ignore rules. Nothing is merged automatically. CI checks that
`THIRD_PARTY_NOTICES.md` matches the dependency graph, so a Dependabot pull request that changes the graph
is merged through a maintenance branch that applies it, runs `node tools/repo-checks/notices.mjs --root .`
(after `npm ci` in `contracts` and `desktop/renderer` and `cargo fetch` in `desktop/host`), reviews the
licences of new components and passes CI. Deferred major updates and the reasons are listed in
`docs/security/DEPENDENCY-ADVISORIES.md`.

Never commit secrets, real user data, personal paths or private screenshots. Test values that look
like credentials must be obviously synthetic and marked with `gitleaks:allow` and a reason.

## Licence

POLARIS is licensed under AGPL-3.0-or-later. By contributing you agree that your contribution is
licensed under the same terms. The POLARIS name and logo are covered by [TRADEMARK.md](TRADEMARK.md).
