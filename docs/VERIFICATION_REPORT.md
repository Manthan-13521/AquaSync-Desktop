# AquaSync Business Desktop V1 — Verification & Benchmark Report

**Date:** 2026-11-29 (IST)  
**Target Stack:** Tauri 2.12 + Rust + SQLite WAL (`rusqlite 0.34`, `synchronous=FULL`, `foreign_keys=ON`) + React 19 + TypeScript + TailwindCSS v4  
**Repository:** `/Users/manthanjaiswal/AquaSync-Desktop`  
**Release Readiness Gate:** **READY FOR CODEX WINDOWS QA HANDOFF / NOT YET PRODUCTION-READY** (live Windows installation, full UI verification, restart recovery inside Windows, and 8-hour stability test are still unverified due to macOS UTM automation permission block `OSStatus error -1743`).

---

## 1. Automated Test Results (Observed After Final Code Edits)

### Rust Unit & Integration Suite (`cargo test` — `src-tauri/tests/core_suite.rs`)
All **16/16** integration & security tests passed in `5.53s` (0 failed, 0 ignored, 0 skipped):
- `test_financial_and_gst_precision` — Integer `i64` paise rounding, milli-unit qty calculations, basis-point GST math, Indian `number_to_words_indian`, 15-char Indian GST regex validation.
- `test_ist_dates_and_calendar_validation` — Leap year (`2024-02-29` vs `2025-02-29`), invalid date rejection (`2025-02-31`), exact 24h `Asia/Kolkata` day epoch bounds.
- `test_auth_login_lockout_and_password_change` — Argon2id verification of `business` / `6250`, `must_change_password` lifecycle, token revocation on logout, 5-attempt progressive lockout.
- `test_ledger_balance_invariant_idempotency_and_cashflow` — Customer balance invariant across `SALE sent/received`, `PAYMENT received/paid/sent`, inline `paid_amount_paise`, `idempotency_key` replay deduplication, canonical cashflow summary, zero balance mismatches.
- `test_inventory_concurrency_and_negative_rejection` — Optimistic concurrency (`expected_version` conflict), `InsufficientStock` rejection, and KPI classification.
- `test_labour_payroll_history_and_vehicles` — Attendance, wage & advance math, full >90-day record preservation, normalized plate deduplication.
- `test_attachments_security_dedup_and_reconcile` — Magic-byte MIME verification, `.exe` & spoofed payload rejection, 10 MB limit, SHA-256 deduplication, PNG thumbnail creation, and startup quarantine of abandoned staging & orphaned objects.
- `test_backup_restore_tamper_detection_and_corruption_safety` — Online SQLite Backup API snapshot, manifest SHA-256 verification, tampered backup rejection, verified restore with `pre_restore_*` preservation, safe `DatabaseCorrupted` refusal.
- `test_attachment_backup_restore_with_images_and_retention` — Attachment binary preservation across backup/restore cycles and retention pruning.
- `test_business_profile_exports_and_gst_invoice_pdf` — Business profile update + GST validation, customer/ledger XLSX exports, PDF ledger statement, and A4 GST Tax Invoice PDF generation & persistence.
- `test_customers_pdf_export_and_filters` — Multi-page customer directory PDF export combined with search/due/date filters.
- `test_full_json_export_and_ledger_pagination` — Full JSON database export (`cmd_export_full_json`) and deterministic multi-page ledger pagination (`page`/`limit`/`totalPages`).
- `test_advanced_analytics_empty_and_populated_edge_cases` — `7d`, `30d`, `yearly` analytics accuracy across empty DBs and mixed sales/payments/labour datasets, including least-performing products and payment method breakdowns.
- `test_security_sql_injection_and_path_traversal` — Parameterized SQL injection safety across search/filter fields and path-traversal rejection in attachment/backup paths.
- `test_unauthorized_invalid_inputs_and_crud_updates` — Missing/expired auth token rejection, malformed payload rejection, labour/inventory update & archive lifecycle.
- `test_persistence_across_restart_and_audit_log` — Reopening SQLite across simulated restarts preserving balances, attachments, audit log entries, and foreign-key integrity.

### Frontend Test & Production Build Verification
- **`pnpm exec tsc --noEmit` & `pnpm run build`:** Passed (`0` TypeScript errors; chunk-split production bundle built in `2.86s` via `vite.config.ts` manualChunks: `react-vendor` `42.76 kB`, `ui-vendor` `69.06 kB`, `index` `374.01 kB`, `charts-vendor` `477.03 kB`).
- **`pnpm test` (`tests/frontend.test.tsx`):** All **12/12** Vitest + React Testing Library specs passed in `980ms` (`3.28s` total duration, zero warnings/errors):
  - Financial & Indian Locale Precision Helpers (2 specs)
  - `CalculatorWidget` chained ops, divide-by-zero, backspace, clear (1 spec)
  - `DateRangePickerPopover` IST presets & `Only Payments` toggle (1 spec)
  - `CustomersPage` UI filters, Has Dues tab, PDF/Excel export IPC calls (1 spec)
  - `CustomerDetailPage` multi-page ledger pagination (1 spec)
  - `InvoicePage` GST Tax Invoice form, CGST/SGST calculation, Indian number-to-words, A4 print preview (1 spec)
  - `LoginPage` invalid credentials error banner & corrupted-DB emergency backup restore UI (1 spec)
  - `StockPage` 4-tier health badges (`Healthy`, `Near Minimum`, `Low Stock`, `Out Of Stock`) & Add Product modal (1 spec)
  - `LabourPage` attendance mark & vehicle management toggle (1 spec)
  - `PaymentsPage` cashflow summary cards & Record Payment modal (1 spec)
  - `SettingsPage` WAL integrity diagnostics & Full JSON export trigger (1 spec)

---

## 2. Performance & 3.325M-Record Stress Test (`aquasync_bench --scale=extreme --endurance-secs=15`)

Executed in release mode (`--release`) after Migration v3 (`003_analytics_cov.sql`) and single-pass `query_analytics_aggregates` optimization against **3,325,000 primary records** (25,000 customers, 50,000 inventory items, 1,000,000 sales + 1,000,000 line items, 1,000,000 payments, 1,000,000 stock movements, 250,000 labour records; seeded in `130.87s`, `ANALYZE` `5.19s`; SQLite DB `1,751.41 MB` + WAL `242.28 MB`):

| Benchmark Operation | Initial Pre-Opt Baseline | Phase 7 (`002_perf_indexes.sql`) | Current (`003_analytics_cov.sql` + Single-Pass) |
| --- | --- | --- | --- |
| **Dashboard Stats** | `6,260.67 ms` cold / `6,306.33 ms` p50 | `303.85 ms` cold / `300.39 ms` p50 | **`301.00 ms` cold / `293.41 ms` p50 (`304.82 ms` p99)** (~21.5x faster than baseline) |
| **Advanced Analytics (30d)** | `7,278.13 ms` cold / `7,270.13 ms` p50 | `2,440.96 ms` cold / `2,441.59 ms` p50 | **`1,151.89 ms` cold / `1,201.28 ms` p50 (`1,233.28 ms` p99)** (~6.1x faster than baseline; ~2.0x faster than Phase 7) |
| **Customers Page 1 Search** | `8.24 ms` cold / `4.33 ms` p50 | `7.22 ms` cold / `4.22 ms` p50 | **`6.86 ms` cold / `4.41 ms` p50 (`5.02 ms` p99)** |
| **Transactions Ledger Page 1** | `0.58 ms` cold / `0.14 ms` p50 | `0.47 ms` cold / `0.19 ms` p50 | **`0.53 ms` cold / `0.20 ms` p50 (`0.24 ms` p99)** |
| **Inventory Page 1** | `45.66 ms` cold / `39.82 ms` p50 | `40.96 ms` cold / `36.08 ms` p50 | **`51.85 ms` cold / `35.93 ms` p50 (`38.09 ms` p99)** |
| **Labour List Page 1** | `171.87 ms` cold / `166.23 ms` p50 | `45.00 ms` cold / `38.45 ms` p50 | **`47.33 ms` cold / `39.06 ms` p50 (`40.36 ms` p99)** |
| **Export 25,000 Customers (.xlsx)** | `0.22 s` (`0.92 MB`) | `0.22 s` (`0.92 MB`) | **`0.23 s` (`0.92 MB`)** |
| **Backup (Online API + SHA-256)** | `34.97 s` (`valid=true`) | `53.55 s` (`valid=true`) | **`63.13 s` (`valid=true`)** |
| **Verified Restore (Stage + Verify)** | `32.69 s` | `51.00 s` | **`60.58 s`** |
| **Endurance Loop (`15s` check)** | Passed (2 cycles / 10s) | Passed (5 cycles / 10s) | **Passed (7 full reconciliation + dashboard cycles in 15s, 0 errors)** |

---

## 3. Rebuilt Windows NSIS Installers (Post-Optimization)

Built cleanly via `cargo-xwin` + `makensis` and staged to `/Users/manthanjaiswal/AquaSync-Windows-Test/`:

1. **Windows ARM64 (`aarch64-pc-windows-msvc`):**
   - File: `AquaSync Business_1.0.0_arm64-setup.exe` (`5,688,171` bytes / `5.42 MiB`)
   - SHA-256: `9dd01b2d94a83f34802f2d3c47e61ced26a6d117fb77bbea4e773bd340443b67`
2. **Windows x64 (`x86_64-pc-windows-msvc`):**
   - File: `AquaSync Business_1.0.0_x64-setup.exe` (`6,412,323` bytes / `6.12 MiB`)
   - SHA-256: `220b45872167ec6d9c88b60035f01e34409abf919fad6720901580cd78d89d2a`

---

## 4. Remaining Unverified Items (For Codex / Windows VM Verification)

- **macOS Terminal -> UTM Permission Blocker (`OSStatus error -1743`):** `utmctl` Automation AppleEvent permission (`errAEEventNotPermitted`) prevented driving the Windows 11 UTM VM from this session.
- **Unverified inside actual Windows 11 environment (MUST pass before production sign-off):**
  1. Actual installation and launch of both `arm64-setup.exe` (native ARM64) and `x64-setup.exe` (x64 emulation on Windows ARM).
  2. Live WebView2 UI responsiveness, startup time, RAM usage, and full offline workflow pass per [WINDOWS_E2E_CHECKLIST.md](file:///Users/manthanjaiswal/AquaSync-Windows-Test/WINDOWS_E2E_CHECKLIST.md).
  3. Real Windows shutdown / abrupt crash recovery and attachment persistence across app upgrades and reboots.
  4. Full **8-hour stability/endurance soak test** in Windows (only a 15-second headless Rust endurance loop was run here).
- **Disk Usage:** Final available space on `/System/Volumes/Data` is **`43 GiB`** (well above the `30 GiB` floor; `/tmp/aquasync_bench_run` cleaned up).
