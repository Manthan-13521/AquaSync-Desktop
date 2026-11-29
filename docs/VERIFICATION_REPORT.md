# AquaSync Business Desktop V1 — Final Independent QA & Release Report

**Date:** 2026-11-29 (IST)  
**Target Stack:** Tauri 2.12 + Rust + SQLite WAL (`rusqlite 0.34`, `synchronous=FULL`, `foreign_keys=ON`) + React 19 + TypeScript + TailwindCSS v4  
**Repository:** `/Users/manthanjaiswal/AquaSync-Desktop`  
**Staging Folder:** `/Users/manthanjaiswal/AquaSync-Windows-Test`  

> **RELEASE GATE VERDICT: NO-GO FOR PRODUCTION DEPLOYMENT** (macOS Terminal -> UTM Control Blocked by `OSStatus error -1743` [`errAEEventNotPermitted`]; **READY FOR LIVE WINDOWS VM QA EXECUTION**). All backend logic, financial math, security controls, durability safeguards, 3.325M-record stress benchmarks, and cross-compiled Windows installers passed independent verification on macOS; actual Windows 11 installation, WebView2 UI responsiveness, Windows restart recovery, and the 8-hour endurance soak remain unverified until run inside the UTM Windows 11 guest.

---

## 1. Feature-Parity Audit Summary

Compared `/Users/manthanjaiswal/AquaSync/app/business/[businessSlug]/admin/*` and `/api/business/*` directly against `/Users/manthanjaiswal/AquaSync-Desktop`:
- Confirmed full single-business Business Suite parity across all 13 feature areas (`Auth`, `AppShell`, `Dashboard`, `Customers`, `CustomerDetail`, `Sales`, `Payments`, `Labour & Vehicles`, `Inventory & Stock`, `Analytics`, `GST Tax Invoice`, `Settings/Backups/Diagnostics`, `Attachments`) and clean exclusion of out-of-scope SaaS/multi-tenant modules (`Pool`, `Hostel`, `Kirana`, `Gym/Razorpay`, `S3/Twilio/Ads`).
- Confirmed original business financial formulas (`compute_customer_financials`, `create_sale`, `create_payment`, `labour` wage & advance math, `stock` milli-unit thresholds, basis-point GST math) are preserved identically with integer `i64` paise/milli precision.

---

## 2. Independent Security & Durability Fixes Applied

1. **Backup Manifest Path-Traversal Prevention (`src-tauri/src/backup.rs`):** Added `validate_safe_rel_path` rejecting empty, absolute, `..` (`ParentDir`), root, or Windows prefix components on `manifest.attachments[*].relative_path` in both `create_backup` and `validate_and_restore_backup`.
2. **Atomic Crash-Safe Database Restore Swap (`src-tauri/src/backup.rs`):** Replaced in-place `fs::copy` with copy-to-temp `.aquasync.db.restoring` + `File::sync_all()` while the live DB/WAL remain untouched, removing `.wal`/`.shm` and calling atomic `fs::rename` only after the staged file is completely synced.
3. **Prior Session Revocation on Password Change (`src-tauri/src/auth.rs`):** Updated `change_password` to delete all other active `auth_sessions` rows for the account while preserving the caller's session token.
4. **WinAnsi PDF Character Sanitization (`src-tauri/src/services/exports.rs`):** Added `sanitize_pdf_text` inside `write_text` (`₹ -> Rs. `, `–`/`—` -> `-`, curly quotes -> ASCII, unsupported non-Latin-1 -> `?`) so builtin Helvetica PDFs never garble rupee symbols or punctuation.
5. **CSP & Dependency Hygiene:** Confirmed strict Tauri CSP (`script-src 'self'`, `frame-ancestors 'none'`), minimal capability permissions (`capabilities/default.json`), Argon2id (`19456` KiB) password hashing, SHA-256 session tokens in RAM, magic-byte upload validation + PNG thumbnail re-encoding, and `pnpm audit --prod` = **0 known vulnerabilities**.

---

## 3. Automated Test Verification (Observed After Final Code Edits)

- **Rust Backend, Security & Durability Suite (`cargo test` — `src-tauri/tests/core_suite.rs`):** **19/19 passed** (`8.74s`, 0 failed, 0 skipped, 0 ignored), including 3 newly added adversarial tests:
  - `test_backup_manifest_path_traversal_rejected_and_source_preserved`
  - `test_password_change_revokes_prior_sessions_and_unicode_pdf_safe`
  - `test_interrupted_tx_rollback_and_source_image_delete`
- **Frontend UI & Integration Suite (`pnpm test` — `tests/frontend.test.tsx`):** **12/12 passed** (`415ms` tests / `1.70s` total, 0 failures) across helpers, widgets, and all pages.
- **TypeScript & Vite Bundle (`pnpm exec tsc --noEmit && pnpm run build`):** Passed cleanly (`0` TS errors; `dist/` vendor chunks built in `3.14s`).

---

## 4. Reproduced Load & Stability Benchmarks (`aquasync_bench`, Release Build)

Reproduced after all security/durability edits on isolated temporary databases (WAL + `synchronous=FULL` + `foreign_keys=ON`):

### Medium Scale (`--scale=medium`: 100,000 primary records; DB `45.70 MB` + WAL `23.59 MB`)
- **Dashboard Stats:** `25.08 ms` cold / **`24.84 ms` p50** (`25.32 ms` p99)
- **Advanced Analytics (30d):** `29.12 ms` cold / **`28.52 ms` p50** (`29.11 ms` p99)
- **Customers Page 1 Search:** `1.52 ms` cold / **`1.32 ms` p50**
- **Transactions Ledger Page 1:** `0.29 ms` cold / **`0.18 ms` p50**
- **Inventory / Labour Page 1:** **`2.20 ms` p50** / **`1.62 ms` p50**
- **2k Customers XLSX Export / Backup / Verified Restore:** `0.02s` (`0.08 MB`) / `1.25s` (`valid=true`) / `1.11s`
- **Endurance (`5s`):** **78** full reconciliation + dashboard cycles cleanly

### Extreme Scale (`--scale=extreme`: 3,325,000 primary records + 1M line items; DB `1,751.41 MB` + WAL `242.28 MB`)
- **Seeding + `ANALYZE`:** `136.13s` seed + `15.28s` `ANALYZE`
- **Dashboard Stats:** `336.65 ms` cold / **`306.36 ms` p50** (`385.58 ms` p99)
- **Advanced Analytics (30d):** `1,292.28 ms` cold / **`1,266.42 ms` p50** (`1,718.03 ms` p99)
- **Customers Page 1 Search:** `23.57 ms` cold / **`4.77 ms` p50** (`6.31 ms` p99)
- **Transactions Ledger Page 1:** `2.90 ms` cold / **`0.21 ms` p50** (`0.48 ms` p99)
- **Inventory Page 1:** `78.78 ms` cold / **`36.75 ms` p50** (`38.01 ms` p99)
- **Labour List Page 1:** `243.78 ms` cold / **`40.54 ms` p50** (`42.54 ms` p99)
- **Export 25,000 Customers (.xlsx):** `0.24s` (`0.92 MB`)
- **Online Backup (`valid=true`) / Verified Restore:** `72.03s` / `82.01s`
- **Endurance (`15s`):** **3** full reconciliation + dashboard cycles cleanly (**8-hour soak unverified**)

---

## 5. Final Rebuilt Windows Installers (Staged to `/Users/manthanjaiswal/AquaSync-Windows-Test/`)

1. **Windows ARM64 (`aarch64-pc-windows-msvc`):**
   - Path: `/Users/manthanjaiswal/AquaSync-Windows-Test/AquaSync Business_1.0.0_arm64-setup.exe`
   - Size: `5,717,216` bytes (`5.45 MiB`)
   - SHA-256: `4683010351eb6682c477faf23beba43b9185906b7416ccb58b0468d9f7485f04`
2. **Windows x64 (`x86_64-pc-windows-msvc`):**
   - Path: `/Users/manthanjaiswal/AquaSync-Windows-Test/AquaSync Business_1.0.0_x64-setup.exe`
   - Size: `6,399,264` bytes (`6.10 MiB`)
   - SHA-256: `0e4a219958c309cf1c9310666071b91a4c30cf0caa9ef92b0ff8376951c8f564`

---

## 6. Genuine Blockers & Mandatory Pre-Release Gates Still Open

- **UTM VM Automation Blocker (`OSStatus error -1743`):** Executing `utmctl list` from this terminal returns `errAEEventNotPermitted`. Per security guidelines, macOS Automation controls were not bypassed.
- **Unverified Gates Required Before Changing NO-GO -> GO:**
  1. Actual Windows 11 ARM64 installation & launch of `arm64-setup.exe` + separate x64-emulation launch of `x64-setup.exe`.
  2. Measurement of real Windows startup time, WebView2 RAM/CPU consumption, and interactive UI walk-through across all 9 pages offline.
  3. Real Windows shutdown/restart/crash durability test and in-place upgrade preservation check.
  4. Genuine **8-hour stability soak test** inside the Windows environment (this macOS harness only ran 5s/15s headless endurance loops).
- **macOS Disk Space:** Available APFS `/System/Volumes/Data` space verified at **`40 GiB`** (above the `30 GiB` floor).
