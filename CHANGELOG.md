# Changelog

All notable changes to POLARIS are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/) once a first release is tagged.

## [Unreleased]

### Added

- **Context Management Engine.** `conversation.context` measures a conversation's context against the
  routed model's declared window (or the loop's fixed budget when the window is unknown), by category,
  with its largest items, duplicate tool outputs, checkpoints and an OK / WARN / HIGH / CRITICAL level.
- **Manual compaction** (`conversation.compact`, `/compact [turns]`): the host folds earlier turns into a
  structured, deterministic digest written from the session log, without a model call. It keeps the
  user's requests word for word, stated constraints, the latest plan, files changed, execution and test
  results, errors, pending approvals and earlier summaries, and leaves the last turns whole.
- **Checkpoints and recovery** (`conversation.restore`, `/restore [checkpoint]`): every summary is a
  checkpoint; restoring appends a record that revokes it and every later one, so the original messages
  return without changing any row of the hash-chained session log.
- **Token efficiency.** Identical tool outputs are sent to the model once (the newest copy stays whole);
  each model turn records its tool-schema size, deduplicated bytes and pruned results; and
  `usage.efficiency` (`/tokens`) reports provider-reported tokens per model and agent, estimates only
  where a provider reported none, per-tool output size, measured savings and ranked sources of waste.
- **Slash commands** in the composer with a searchable, keyboard-driven menu and an extensible registry:
  `/help /context /compact /restore /tokens /budget /model /agents /skills /tools /mcp /status /clear
  /reset /stop /retry /diagnostics /settings`. `/reset`, `/restore` and `/stop` ask for confirmation.
- Open-source project files: `SECURITY.md`, `CONTRIBUTING.md` (both also in Arabic), this changelog, a
  code of conduct, issue and pull-request templates, Dependabot, and a security workflow (weekly
  dependency audits, OSV-Scanner, a licence check of `THIRD_PARTY_NOTICES.md`, and CodeQL once the
  repository is public).

### Fixed

- Three Markdown patterns in the renderer were quadratic on adversarial model output (seconds of UI
  freeze on a long line); they now run in linear time.
- Remote egress treated IPv6 addresses that carry an IPv4 address (IPv4-compatible, NAT64, 6to4, SIIT)
  and the deprecated site-local range as public; they are now checked as the address they carry.
- Two tests encoded Windows-only facts and failed on other hosts; they now assert the real invariants.

### Security

- serde_json 1.0.151 → 1.0.157 (RUSTSEC-2026-0650, -0649, -0659), serde 1.0.229 (yanked) → 1.0.230,
  and npm semver 6.3.1 → 6.3.2 (GHSA-rfgr-cjwv-66j6).

- jsdom 25.0.1 → 31.3.0 in the renderer tests: brings parse5 8.1.1, which fixes GHSA-wp8c-jm64-5g84 (high,
  denial of service). parse5 is used by tests only and is not shipped.

### Dependencies

- rusqlite 0.44, base64 0.23, ajv 8.21, json-schema-to-typescript 17 and taiki-e/install-action 2.91.5.
  Generated contract types now describe free-form objects as `unknown` values. Working on the contracts or the
  renderer needs Node.js 22.22.2 or newer.
- Clippy in Rust 1.101 is clean again: two test modules moved to the end of their files.
- Tauri 2.11.5 → 2.13.1 (crates and `@tauri-apps/api`/`cli`): removes all eight `cargo audit` warnings
  (glib, chrono, proc-macro-error and five `unic-*` crates) and shrinks the Cargo graph from 1055 to 438
  crates. Also miniz_oxide 0.9.1 (rejects incomplete Huffman trees in untrusted ZIP and PDF streams),
  sha2 0.11, getrandom 0.4, zeroize 1.9.2, json-schema-to-typescript 16 (identical generated types) and
  taiki-e/install-action 2.91.1.
- Dependabot: grouped weekly version updates and grouped security updates for every ecosystem in use;
  deferred major updates are ignored for version updates only, with reasons documented.

## [0.1.0] — pre-release

First private pre-release of POLARIS: a local-first agentic desktop environment for Windows with one
policy gateway for every tool call, an AppContainer sandbox, a real browser behind a navigation policy,
verified document deliverables, scheduled missions, connectors and remote MCP servers, memory with
approval, and an Arabic and English interface. See the README for the full description.
