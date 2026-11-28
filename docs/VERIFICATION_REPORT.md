# AquaSync Business Desktop V1 — Verification & Benchmark Report

**Date:** 2026-11-29 (IST)  
**Target Stack:** Tauri 2.12 + Rust 1.100.1 + SQLite WAL (`rusqlite 0.34`, `synchronous=FULL`) + React 19 + TypeScript + TailwindCSS v4  
**Repository:** `/Users/manthanjaiswal/AquaSync-Desktop`

---

## 1. Automated Test Results (Observed After Final Code Edits)

### Rust Unit & Integration Suite (`cargo test` — `src-tauri/tests/core_suite.rs`)
All **9/9** integration & unit test suites passed in `5.52s`:
- `test_financial_and_gst_precision` — Integer `i64` paise rounding, milli-unit qty calculations, basis-point GST math, Indian `number_to_words_indian` (`ZERO RUPEES ONLY` through `ONE CRORE RUPEES ONLY`), 15-char Indian GST regex validation.
- `test_ist_dates_and_calendar_validation` — Leap year (`2024-02-29` vs `2025-02-29`), invalid date (`2025-02-31`), exact 24h `Asia/Kolkata` day epoch bounds.
- `test_auth_login_lockout_and_password_change` — Argon2id (`m=19456, t=2, p=1`) verification of provisioned account `business`, `must_change_password` lifecycle, token invalidation on logout, 5-attempt progressive lockout.
- `test_ledger_balance_invariant_idempotency_and_cashflow` — Customer balance invariant across `SALE sent/received`, `PAYMENT received/paid/sent`, inline `paid_amount_paise`, `idempotency_key` replay deduplication, canonical cashflow summary, zero balance mismatches, and fix for Web defect #1 (`PAYMENT` `sent` + `paid` match).
- `test_inventory_concurrency_and_negative_rejection` — Optimistic concurrency (`expected_version` conflict detection), `InsufficientStock` rejection, and live KPI threshold classification.
- `test_labour_payroll_history_and_vehicles` — Attendance, wage & advance math, full historical record preservation (>90 days old retained), normalized plate deduplication.
- `test_attachments_security_dedup_and_reconcile` — Magic-byte MIME verification, `.exe` & spoofed payload rejection, 10 MB limit enforcement, SHA-256 content deduplication, PNG thumbnail creation, and startup quarantine of abandoned staging & orphaned objects.
- `test_backup_restore_tamper_detection_and_corruption_safety` — Online SQLite Backup API snapshot, manifest SHA-256 verification, tampered backup DB rejection, verified restore with `pre_restore_*` preservation, and safe `DatabaseCorrupted` refusal without auto-overwriting damaged DBs.
- `test_business_profile_exports_and_gst_invoice_pdf` — Business profile update + GST validation, customer/ledger XLSX exports (`rust_xlsxwriter`), PDF ledger statement (`printpdf`), and A4 GST Tax Invoice PDF generation & persistence.

### Frontend Test & Build Verification
- **`pnpm exec tsc --noEmit`:** Passed cleanly (0 errors).
- **`pnpm run build`:** Passed in `2.85s` (`dist/` bundle built cleanly).
- **`pnpm test` (`tests/frontend.test.tsx`):** **4/4** Vitest tests passed (`915ms`):
  - Paise/milli-unit/tax precision helpers & Indian currency formatting
  - JS/Rust parity for `numberToWordsIndian`
  - `CalculatorWidget` evaluation, divide-by-zero handling, clear
  - `DateRangePickerPopover` IST presets & `Only Payments` toggle

---

## 2. Performance & 3.325M-Record Stress Test (`aquasync_bench --scale=extreme`)

Executed in release mode (`--release`) against **3,325,000 primary records** (25,000 customers, 50,000 inventory items, 1,000,000 sales + 1,000,000 sale line items, 1,000,000 payments, 1,000,000 stock movements, 250,000 labour records; SQLite DB `1,617.11 MB` + WAL `236.98 MB`):

| Benchmark Operation | Before Phase 7 Optimization | After Phase 7 (`002_perf_indexes.sql` + Single-Pass SQL) |
| --- | --- | --- |
| **Dashboard Stats** | `6,260.67 ms` cold / `6,306.33 ms` p50 | **`303.85 ms` cold / `300.39 ms` p50 (`306.55 ms` p99)** (~20.8× faster) |
| **Advanced Analytics (30d)** | `7,278.13 ms` cold / `7,270.13 ms` p50 | **`2,440.96 ms` cold / `2,441.59 ms` p50 (`2,455.47 ms` p99)** (~3.0× faster) |
| **Customers Page 1 Search** | `8.24 ms` cold / `4.33 ms` p50 | **`7.22 ms` cold / `4.22 ms` p50 (`5.06 ms` p99)** |
| **Transactions Ledger Page 1** | `0.58 ms` cold / `0.14 ms` p50 | **`0.47 ms` cold / `0.19 ms` p50 (`0.22 ms` p99)** |
| **Inventory Page 1** | `45.66 ms` cold / `39.82 ms` p50 | **`40.96 ms` cold / `36.08 ms` p50 (`37.59 ms` p99)** |
| **Labour List Page 1** | `171.87 ms` cold / `166.23 ms` p50 | **`45.00 ms` cold / `38.45 ms` p50 (`41.67 ms` p99)** (~4.3× faster) |
| **Export 25,000 Customers (.xlsx)** | `0.22 s` (`0.92 MB`) | **`0.22 s` (`0.92 MB`)** |
| **Backup (Online Backup + SHA-256)** | `34.97 s` (`valid=true`) | **`53.55 s` (`valid=true`, larger index DB)** |
| **Verified Restore (Stage + Verify)** | `32.69 s` | **`51.00 s`** |
| **Endurance Loop (`10s` check)** | Passed (2 cycles) | **Passed (5 full dashboard + balance reconciliation cycles, 0 errors)** |

---

## 3. Cross-Compiled Windows NSIS Installers

Built cleanly via `cargo-xwin v0.24.2` + `makensis v3.13` + `lld-link 23.1.6` and staged to `/Users/manthanjaiswal/AquaSync-Windows-Test/`:

1. **Windows ARM64 (`aarch64-pc-windows-msvc`):**
   - File: `AquaSync Business_1.0.0_arm64-setup.exe` (`5.41 MiB`)
   - SHA-256: `96b8ec5895cb88a16daf4b1f397e470d4372d17d8d9da0c182f4d47a79df5fa1`
2. **Windows x64 (`x86_64-pc-windows-msvc`):**
   - File: `AquaSync Business_1.0.0_x64-setup.exe` (`6.08 MiB`)
   - SHA-256: `f71270912bb852ff7950b98a4385bc9400c0aa7ee7dcfd112eddd69851a9d5c9`

---

## 4. Known Genuine Blockers & Notes

- **macOS Terminal -> UTM Control Permission (`OSStatus error -1743`):** Executing `utmctl list` from this terminal session failed with `OSStatus error -1743` (`errAEEventNotPermitted` — macOS Automation permission is not granted to control UTM.app from the headless agent shell). As a result, live GUI installation and 8-hour interactive runs inside the Windows 11 ARM64 VM could not be driven remotely from this terminal. Both Windows installers (`arm64-setup.exe` and `x64-setup.exe`), SHA-256 hashes, and [WINDOWS_E2E_CHECKLIST.md](file:///Users/manthanjaiswal/AquaSync-Windows-Test/WINDOWS_E2E_CHECKLIST.md) have been staged directly into the VM's shared directory `/Users/manthanjaiswal/AquaSync-Windows-Test/`.
- **Disk Usage:** Final available space on `/System/Volumes/Data` is `43 GiB` (well above the `30 GiB` safety floor).
