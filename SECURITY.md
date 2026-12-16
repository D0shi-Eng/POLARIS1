# Security policy

**English** · [العربية](SECURITY.ar.md)

POLARIS runs AI agents that read files, execute code, browse the web and call services on the user's
computer, so security reports are welcome and taken seriously.

## Reporting a vulnerability

Please **do not open a public issue**. Report privately through GitHub:
**Security → Report a vulnerability** on this repository
(<https://github.com/D0shi-Eng/POLARIS1/security/advisories/new>).

Include, as far as you can:

- the affected component (host crate, renderer, contracts, a tool, a connector or MCP integration);
- the version or commit you tested;
- steps to reproduce, or a proof of concept that does not touch third-party systems;
- the impact you expect (for example: a sandbox escape, a path outside the workspace, a tool running
  without its approval, a secret reaching the model or a log, a request to a private address).

Do not include real credentials or other people's data. If a key was exposed while you tested,
revoke it.

## What to expect

- An acknowledgement once the report has been read, and an assessment after reproduction.
- Fixes are developed in a private advisory and released with credit to the reporter, unless you
  ask not to be named.
- This is a small project run by its maintainer; there is no bug bounty.

## Supported versions

POLARIS is pre-release. Only the latest commit on `main` receives security fixes.

## Scope

In scope: the code in this repository and the way it uses its dependencies — the tool gateway and
its approvals, the AppContainer sandbox, the path broker, the browser navigation policy and request
interceptor, connector and MCP egress, credential handling, the IPC contracts, prompt-injection
defences, memory scoping between projects, and the context and token engines.

Out of scope: vulnerabilities in model providers, in third-party MCP servers or connectors you add
yourself, in Windows or WebView2, and model behaviour that stays within the permissions the gateway
enforces (an agent giving a wrong answer is a quality issue, not a vulnerability).

## How POLARIS is secured

The design and its controls are described in [docs/public/en/09-security.md](docs/public/en/09-security.md)
and the threat model in [docs/security/THREAT-MODEL.md](docs/security/THREAT-MODEL.md). Every push runs
gitleaks over the full history, a repository secret scan, `cargo audit`, `npm audit` and the full test
suites; a weekly workflow repeats the dependency audits and OSV-Scanner. Triaged scanner findings are in
[docs/security/SECRET-SCAN-TRIAGE.md](docs/security/SECRET-SCAN-TRIAGE.md) and
[docs/security/DEPENDENCY-ADVISORIES.md](docs/security/DEPENDENCY-ADVISORIES.md).
