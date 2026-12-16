## Summary

<!-- What changes and why. Link the issue it closes. -->

## How it was tested

<!-- Commands you ran and their results. Say which tests are real and which use fixtures. -->

- [ ] `cargo test --workspace` (in `desktop/host`)
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `npm run verify` (in `desktop/renderer`)
- [ ] `npm run verify` (in `contracts`), if a contract changed

## Checklist

- [ ] No test was skipped, weakened or removed to make the build pass.
- [ ] Any new IPC operation has a schema, a registry record and positive and negative contract tests.
- [ ] Every tool call still goes through the gateway; nothing new widens what an agent may do without approval.
- [ ] User-facing text exists in both `*-en.ts` and `*-ar.ts`.
- [ ] Code comments are in Arabic and identifiers in English, as in the rest of the code.
- [ ] No secrets, personal paths or private data in code, tests, fixtures or screenshots.
- [ ] `CHANGELOG.md` is updated for user-visible changes.
