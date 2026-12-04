# POLARIS

**English** · [العربية](README.ar.md)

I'm building POLARIS as a local-first agentic desktop environment for Windows. You describe the
work, and AI agents do it on your own machine: they plan, write and run code in a sandbox, drive a
real browser, call the services you connect, and hand back documents, spreadsheets, decks and
sites that have been checked. Every action goes through one policy gateway, anything risky waits
for your approval, and every result carries the evidence it was built from.

> **Status: pre-release, private.** Windows 11 only, and the executable is not code-signed yet.
> Every figure in this repository was measured; anything I have not measured is marked as such.

<p align="center">
  <img src="docs/public/images/polaris-home-ar.jpg" alt="POLARIS home screen in Arabic: new task, build and create cards, and the task composer" width="49%">
  <img src="docs/public/images/polaris-conversation-ar.jpg" alt="An Arabic conversation: POLARIS ran Python in its sandbox and answered with the sum 5050 and the average 50.5" width="49%">
</p>
<p align="center"><sub>The installed build on Windows 11, model <code>gpt-5.6-luna</code> through Codex CLI, 2026-12-04.</sub></p>

---

## Contents

1. [Capabilities](#capabilities)
2. [Requirements](#requirements)
3. [Libraries and runtimes](#libraries-and-runtimes)
4. [Build and run](#build-and-run)
5. [Architecture](#architecture)
6. [End-to-end workflow](#end-to-end-workflow)
7. [Agents](#agents)
8. [Memory](#memory)
9. [Tools, skills and connectors](#tools-skills-and-connectors)
10. [Security model](#security-model)
11. [Testing](#testing)
12. [Repository layout](#repository-layout)
13. [License](#license)

---

## Capabilities

| Area | What it does |
|---|---|
| Missions | Each request becomes a mission run by one agent loop: a plan the agent keeps up to date (`update_plan`), a contract of deliverables, a budget, and a completion proof at the end |
| Long missions | An open plan step blocks the final reply. The turn cap starts at 60 and grows with measured progress, up to 240 |
| Models | Local (llama.cpp server, Ollama, LM Studio, any OpenAI-compatible server on loopback), remote with your own key (OpenAI, Anthropic, Google, Groq, OpenRouter, xAI and others), and the Codex and Claude CLIs with their own sign-in |
| Routing | A model you pick, the project or user default, or a capability match, with a reasoning-effort control for every provider |
| Agents | A coordinator and 300 specialists across 20 domains, each with its own method, checks, tools and budget |
| Skills | 87 instruction skills (content, data, design, media, programming, automation and more) that enter the prompt when a request needs them |
| Execution | Windows PowerShell, Python and Node.js (npm, Vite 8 builds) inside an AppContainer and a Job Object. npm keeps its cache and project inside the mission workspace and install scripts do not run. No network unless you approve it |
| Browser | A real headless Chromium (Microsoft Edge) with JavaScript; the host's navigation policy checks every request |
| Files | Word, Excel (with charts), PowerPoint, PDF (Arabic included), HTML, Markdown and CSV, each reopened and verified after it is written |
| Connectors | An add-ons catalog of 208 entries; 44 built-in read-only REST presets (GitHub, Gmail, Google Calendar and Drive, Outlook, Stripe, Airtable, HubSpot, Cloudflare, CoinGecko and more); generic REST, OpenAPI import and remote MCP servers |
| Memory | Mission, project and user memory searched with BM25, Arabic and English stemming and reciprocal-rank fusion, plus optional semantic vectors. Nothing an agent proposes is kept without your approval |
| Automation | Scheduled missions (never pre-approved) and desktop control of the windows you grant |
| Languages | Arabic and English. Every message line, paragraph, list item and table cell follows the direction of its own language |

## Requirements

| Item | Version |
|---|---|
| OS | Windows 11 x64 (Windows 10 22H2 may work; I have not tested it) |
| WebView2 Runtime | Evergreen (ships with Windows 11) |
| Rust toolchain | 1.89 or newer, MSVC target `x86_64-pc-windows-msvc` |
| Visual Studio Build Tools | 2022 with "Desktop development with C++" |
| Node.js | 22 LTS or newer (24 is what I test with and what CI uses); missions can use it too when it is installed |
| Python | 3.11 or newer on PATH for the code sandbox (optional; POLARIS keeps its own copy) |
| Microsoft Edge | Any current version, for the real-browser tool |
| A model | At least one: a local OpenAI-compatible server (for example `llama-server` on `127.0.0.1:8080`), Ollama, LM Studio, a remote API key, or the Codex or Claude CLI |
| Hardware | 16 GB of RAM at minimum; a GPU with 12 GB of VRAM or more if you want comfortable local models |

## Libraries and runtimes

**Host (Rust, `desktop/host`):** a workspace of six crates. `core` holds all domain logic and no
UI, `app` is the thin Tauri shell, `providers` holds the model adapters, `win` holds the Windows
sandbox and desktop APIs, and `maint` and `harness` cover maintenance and measurement.

| Library | Use |
|---|---|
| `tauri` 2 | Desktop shell, IPC, custom protocol |
| `rusqlite` 0.42 (`bundled`) | The single local database (missions, memory, audit, connectors) |
| `serde`, `serde_json` | Contracts and IPC payloads |
| `boon` 0.6 | JSON Schema validation of every IPC message against the contracts |
| `sha2` 0.10 | Content digests and the hash-chained audit log |
| `ed25519-dalek` 3 | Update-manifest signature verification |
| `url` 2.5 | Web address parsing for the navigation policy |
| `miniz_oxide` 0.8 | OOXML (docx, xlsx, pptx) and PDF streams |
| `base64` 0.22, `getrandom` 0.3 | DevTools screenshots; the OAuth `state` and PKCE verifier |
| `windows-sys` 0.61 | AppContainer, Job Objects, UI Automation, process control |

**Renderer (TypeScript, `desktop/renderer`)**

| Library | Version |
|---|---|
| React / React DOM | 18.3.1 |
| `@tauri-apps/api` | 2.9.0 |
| `ajv`, `ajv-formats` | 8.20.0 / 3.0.1 (contract validation in the UI) |
| Vite, `@vitejs/plugin-react` | 6.4.6 / 4.3.4 |
| TypeScript | 5.7.3 |
| `jsdom` | 25.0.1 (UI tests) |

**Contracts (`contracts`):** JSON Schemas for every IPC request, result and audit event, with
generated TypeScript types and 678 positive and negative fixture tests.

## Build and run

```powershell
# 1. UI
cd desktop/renderer
npm ci
npm run build

# 2. Desktop executable (the only release build I accept)
cd ../host
cargo build --release -p polaris-host --features custom-protocol

# 3. Run
./target/release/polaris-desktop.exe
```

Then open **Settings → Providers**, connect a provider, turn on a model under **Settings →
Models**, and pick it from the menu above the conversation.

Tests:

```powershell
cd desktop/host;     cargo test --workspace
cd desktop/renderer; npm test
cd contracts;        npm run verify
```

## Architecture

```mermaid
flowchart LR
  subgraph UI["Renderer · React + TypeScript"]
    Home[Composer & conversation]
    Pages[Add-ons · Skills · Agents · Library · Settings]
  end
  subgraph Host["Host · Rust (core)"]
    IPC[IPC gateway<br/>schema-validated envelopes]
    P02[P02 Models<br/>providers · routing · invocation]
    P03[P03 Missions<br/>agent loop · plan · specialists]
    P04[P04 Tool gateway<br/>capabilities · policy · approvals]
    P05[P05 Memory · web · desktop]
    P06[P06 Connectors<br/>REST · OpenAPI · MCP]
    P08[P08 Execution · browser · artifacts]
    DB[(SQLite<br/>missions · memory · audit)]
    Audit[Hash-chained audit log]
  end
  subgraph OS["Windows"]
    Sandbox[AppContainer + Job Object]
    Edge[Headless Edge]
    Cred[Credential Manager]
  end
  Models[(Local or remote models<br/>CLI providers)]
  Home & Pages -->|invoke| IPC
  IPC --> P03 & P02 & P04 & P06 & P05 & P08
  P03 -->|prompt + tools| P02 --> Models
  P03 -->|tool call| P04
  P04 --> P05 & P06 & P08
  P08 --> Sandbox & Edge
  P06 --> Cred
  P02 & P03 & P04 & P05 & P06 & P08 --> DB
  P04 --> Audit
```

The rules I hold everywhere:

- **One gateway.** No agent, skill or connector touches the system directly. Every tool call
  passes the capability, policy, budget and approval checks in `P04`.
- **Contracts first.** Both sides validate every IPC message against a JSON Schema, and the
  contract itself rejects any field that looks like a secret.
- **Data is never an instruction.** File contents, web pages, tool output and messages from other
  agents are marked untrusted and can never widen what an agent is allowed to do.
- **Evidence over claims.** A mission is not `COMPLETED` until its deliverables exist, reopen
  and match the contract.

## End-to-end workflow

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant UI as Renderer
  participant M as Mission runtime (P03)
  participant R as Router (P02)
  participant L as Model
  participant G as Tool gateway (P04)
  participant X as Sandbox / Browser / Connector
  U->>UI: Request (+ attachments, model, effort)
  UI->>M: mission.create → mission.start
  M->>M: Contract: deliverables, budget, risk
  M->>R: Route (manual / default / capability)
  loop Agent loop: one conversation, written to the session log
    M->>L: Instructions + memory + matched skills + offered tools
    L-->>M: Tool calls (update_plan, delegate_task, run_python, write_file…) or a final reply
    M->>G: Invoke (capability, policy, budget)
    alt Risky or external effect
      G-->>UI: Approval request
      U-->>G: Approve / deny
    end
    G->>X: Execute
    X-->>G: Result (marked untrusted, injection probe)
    G-->>M: Result + audit entry
    Note over M: An open plan step blocks the final reply, and the turn cap grows with measured progress
  end
  M->>M: Verify deliverables (reopen, contract check)
  M-->>UI: Answer, file cards, completion proof
  M->>M: Propose memory (waits for approval)
```

Failures are explicit states, never silent: a provider out of credit
(`PROVIDER_CREDIT_EXHAUSTED`, with the numbers and a fix), a rate limit (it waits for the
provider's `retry-after`), a context that is too large (the output cap is halved and the call
retried), repeated denials, tampered inputs and incomplete deliverables.

## Agents

```mermaid
flowchart TB
  Req[Request] --> Coord[Coordinator]
  Coord -->|implicit route| Direct[Small task: done directly]
  Coord -->|delegate_task| Pick{Specialist selection<br/>request keywords<br/>shortlist of 8}
  Pick --> S1[Specialist agent<br/>method · checks · tool list · budget]
  Pick --> S2[Reviewer]
  S1 -->|report.md + evidence| Coord
  S2 -->|independent review| Coord
  Coord --> Out[Deliverables + answer]
  Lib[(Skills library<br/>87 skills)] -.method into prompt.-> Coord
  Dir[(Agent directory<br/>300 specialists · 20 domains)] -.definitions.-> Pick
```

- **Roles** (planner, builder, reviewer) describe where an agent sits in the workflow;
  **specialists** add a domain's method and checks. Neither grants authority: tools come from the
  agent's own list, and every call still passes the gateway.
- Every specialist has a frozen definition: a tool list drawn from its domain profile, a turn and
  tool-call budget, a private memory namespace, and a report contract (`Summary` plus one section
  per check) that is graded before the coordinator accepts it.
- The model never chooses its own identity. It proposes an id from a shortlist the runtime built,
  and the runtime validates it.

## Memory

```mermaid
flowchart LR
  Turn[Finished turn] --> Prop[Agent proposes a memory<br/>bounded text]
  Prop -->|you approve| Store[(SQLite memory<br/>scope: mission · project · user)]
  Prop -->|denied| Drop[Discarded]
  Q[New request] --> Lex[BM25 + Arabic/English stemming]
  Q --> Sem[Optional semantic vectors<br/>local embedding server]
  Lex & Sem --> RRF[Reciprocal-rank fusion]
  Store --> Lex & Sem
  RRF --> Ctx[Top memories → prompt<br/>marked as unverified]
```

- Whatever an agent proposes is saved only after you approve it, and it stays labelled
  *unverified*: it is never treated as fact. Raw reasoning, secret-looking text and whole pages are
  refused before you are even asked. The runtime also keeps its own working notes for each
  mission, labelled as system-generated.
- Each context retrieves its own scope only; nothing leaks from one project to another.
- On the held-out set: precision went from 0.511 to 0.794, recall from 0.750 to 0.833, with zero
  cross-scope leaks.

## Tools, skills and connectors

- **Tools** are registered descriptors with declared effects (`READ_LOCAL`, `NETWORK_EGRESS`,
  `PROCESS_EXECUTION` and so on), a risk class and an input schema. Commands are classified
  (network, package install, system configuration, elevation) before they run.
- **Skills** are instruction packs. A skill's method and checks enter the prompt when routing
  matches the request, and turning a skill off takes it out of routing. One file
  (`desktop/renderer/src/p04/skill-library.json`) feeds both the gallery and the host.
- **Connectors** all run through one gateway: rate limits, response-size caps, secrets kept in the
  Windows Credential Manager (never in the database or the UI), and read-only operations for the
  built-in presets. MCP server output is always untrusted, and every remote call needs approval.

## Security model

| Threat | Control |
|---|---|
| Prompt injection from files, pages or tools | Content is marked untrusted and cannot grant tools or approvals; instructions come from the user only |
| Reading outside the workspace | The path broker refuses, including Windows junctions that escape the root |
| Destructive or external actions | Approval is required, and repeated denials stop the mission |
| Code execution | AppContainer and a Job Object; no network without a capability; a launch with invalid input is refused before any process exists |
| Secrets | Credential Manager only; the contracts reject secret-shaped fields; logs redact keys |
| Exfiltration through the browser | Every request passes the navigation policy; private and loopback ranges are blocked by default |
| Tampering | Protected inputs are hashed, a changed file rejects the result, and the audit log is hash-chained |
| Supply chain | Pinned dependencies and CI actions pinned by commit SHA; `cargo audit`, `npm audit`, gitleaks and a repository secret scan run in CI on every push |

## Testing

| Suite | Result (2026-12-04, Windows 11 and CI on `windows-latest`) |
|---|---|
| `cargo test --workspace` | 1523 passed · 0 failed · 22 ignored (real-model, embedding-server and public-network measurements) |
| Renderer (`npm test`) | 259 passed · 0 failed |
| Contracts (`npm run verify`) | 678 passed · 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 warnings |
| `cargo audit` / `npm audit` | 0 vulnerabilities (8 upstream advisories documented) |
| Native harness, real model (`codex-cli:gpt-5.6-luna`) | 7/7 missions; cancel, schedule and restart: 29 checks, 0 failed |

CI (`.github/workflows/ci.yml`, on Windows) runs all of the above on every push and pull request
to `main` and `develop`, together with the release build, `cargo audit`, `npm audit`, gitleaks
and the repository secret scan. The 22 ignored tests need a real model, a local embedding server,
a public MCP server or saved private runs, and each one names its requirement in its `#[ignore]`
reason. Secret-scan triage is in `docs/security/SECRET-SCAN-TRIAGE.md` and the dependency
advisories are in `docs/security/DEPENDENCY-ADVISORIES.md`.

### Records kept outside this repository

I don't publish measurement evidence (`evidence/`) or my internal working records
(`docs/remediation/`, `docs/plan/`, `docs/quality/`, `docs/phases/`): they hold machine paths and
raw native runs. Some ADRs and code comments cite them as provenance. Nothing in the build, the
tests or CI reads them, and a fresh clone of this repository builds and passes every suite above.
To reproduce a measurement, run its test or the native harness (`polaris-p08-native --out <dir>`);
the results are written as `*.local.json` and stay local.

## Repository layout

```
contracts/          JSON Schemas, generated types, fixtures and contract tests
desktop/host/       Rust workspace: core, app, providers, win, maint, harness
desktop/renderer/   React UI, localization (ar/en), UI tests
tools/              Catalog, provider and CSS generators; pre-release secret scan and notices (tools/repo-checks)
docs/               ADRs, architecture, public guides (ar/en), security (threat model, secret-scan triage, advisories)
.github/workflows/  CI on Windows
```

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE), [NOTICE](NOTICE),
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [TRADEMARK.md](TRADEMARK.md). Service names
in the add-ons catalog are trademarks of their owners; no affiliation is implied.
