# Developer & QA Testing Guide (V1.1)

## Automated Checks
```bash
# 1. Regenerate & verify machine-readable schema matches implementation
cd src-tauri && cargo run --bin aquasync-agent -- schema --json > ../.aquasync-ai/schemas/aquasync-agent-schema.json

# 2. Rust backend, proposal approval security, adversarial injection & schema contract tests
cd src-tauri && cargo test

# 3. Frontend TypeScript & Vitest integration tests (including shortcuts & Approvals UI)
pnpm exec tsc --noEmit && pnpm test
```

## Building Windows V1.1 Installers (macOS cross-compile)
- Ensure `src-tauri/binaries/aquasync-agent-*` or bundled CLI binary & `.aquasync-ai/` resource copy stay current without shipping benchmark fixtures (`aquasync_bench`) unnecessarily into end-user binaries.
- Never modify `/Users/manthanjaiswal/AquaSync` or `/Users/manthanjaiswal/AquaSync-Desktop-V1-Release`.
- Maintain `>= 30 GiB` free storage on macOS `/System/Volumes/Data` (`df -h /System/Volumes/Data`).
