# Database Data Dictionary (Schema v4)

All monetary columns ending in `_paise` store `INTEGER` paise (`₹1.00 = 100`).
All quantity columns ending in `_milli` store `INTEGER` milli-units (`1.000 = 1000`).
All tax rates ending in `_bps` store `INTEGER` basis points (`1% = 100 bps`).

## Core V1 Business Tables (`001`–`003`)
- `auth_account`: Single local owner account (`username = 'business'`). Stores Argon2id `password_hash`, `must_change_password`, lockout counters.
- `business_profile` (`id = 1`): Business name, GSTIN, default tax basis points, theme, backup schedule settings.
- `customers` (`id` UUID): `name`, `phone`, `business_name`, `gst_number`, `address`, cached `total_purchase_paise`, `total_paid_paise`, `current_due_paise`, `updated_at`.
- `transactions` (`id` UUID):
  - `category`: `'SALE' | 'PAYMENT'`
  - `transaction_type`: `'sent' | 'received' | 'paid'`
  - `amount_paise`, `paid_amount_paise` (inline sale receipt), `transportation_cost_paise`, `payment_method` (`'cash' | 'upi' | NULL`), `tx_date` (`YYYY-MM-DD` IST), `tx_date_epoch_ms`, `receipt_attachment_id`, `idempotency_key` (unique).
- `transaction_items`: Line items (`name`, `qty_milli`, `price_paise`) for `SALE` transactions.
- `inventory_items` (`id` UUID): `name`, `sku` (unique), `category`, `unit`, `current_stock_milli`, `minimum_stock_milli`, `version` (optimistic concurrency), `is_archived`.
- `inventory_transactions` (`id` UUID): `txn_code`, `item_id`, `action` (`'STOCK_IN' | 'STOCK_OUT'`), `reason`, `quantity_milli`, `previous_stock_milli`, `new_stock_milli`.
- `labour_staff`, `labour_attendance`, `labour_payments`, `labour_advances`, `vehicles`, `invoices`, `attachments`, `audit_log`.

## V1.1 Tables (`004_v1_1_ai_automation.sql`)
- `app_metadata`: `db_instance_id` (UUID binding proposals/approvals strictly to this DB), `app_version`, `initialized_at`.
- `agent_sessions`: Scoped expiring agent tokens (`scope IN ('read', 'propose')`, `agent_source`, `revoked_at`).
- `proposal_batches`: Header (`id`, `db_instance_id`, `status`, `content_sha256`, `preconditions_json`, `summary_json`, `source_document_json`, `expires_at`).
- `proposal_items`: Row-level payload (`operation_type`, `payload_json`, `uncertain_fields_json`, `verified_by_owner`, `row_status`, `warnings_json`, `preview_json`, `row_sha256`).
- `proposal_approvals`: Single-use owner approval binding (`id`, `batch_id`, `approved_item_ids_json`, `bound_content_sha256`, `bound_db_instance_id`, `bound_preconditions_json`, `approved_by_account_id`, `expires_at`, `consumed_at`, `revoked_at`).
- `ai_audit_events`: Immutable indexed AI/proposal lifecycle log (`before_json`, `after_json`, `proposal_snapshot_sha256`, `attachment_refs_json`, `reversal_of_id`, `approved_at`, `executed_at`).
- `keyboard_shortcuts`: Owner shortcut key overrides (`action_id`, `keys`).
