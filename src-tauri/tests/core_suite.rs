use aquasync_business_desktop_lib::auth::{
    auth_status, change_password, hash_password, login, logout, require_session, verify_password,
    DEFAULT_BOOTSTRAP_ARGON2_HASH,
};
use aquasync_business_desktop_lib::backup::{create_backup, list_backups, validate_and_restore_backup};
use aquasync_business_desktop_lib::db::{open_connection, run_migrations, seed_defaults, DbPaths};
use aquasync_business_desktop_lib::error::AppError;
use aquasync_business_desktop_lib::models::*;
use aquasync_business_desktop_lib::services::{
    analytics, business, calc_line_amount_paise, calc_tax_paise, customers, exports, inventory,
    ist_end_exclusive_epoch_ms, ist_start_of_day_epoch_ms, labour, ledger, number_to_words_indian,
    parse_date_key, validate_gst_number,
};
use aquasync_business_desktop_lib::state::AppState;
use aquasync_business_desktop_lib::storage::{
    detect_allowed_magic, get_attachment_preview, reconcile_attachments, sanitize_filename,
    store_attachment_bytes, MAX_ATTACHMENT_BYTES,
};
use rusqlite::Connection;
use std::fs;
use tempfile::TempDir;

fn setup_test_env() -> (TempDir, DbPaths, Connection) {
    let dir = TempDir::new().unwrap();
    let paths = DbPaths::from_data_dir(dir.path().to_path_buf()).unwrap();
    let mut conn = open_connection(&paths.db_path).unwrap();
    run_migrations(&mut conn, &paths.db_path, &paths.backups_dir).unwrap();
    seed_defaults(&conn, DEFAULT_BOOTSTRAP_ARGON2_HASH).unwrap();
    (dir, paths, conn)
}

#[test]
fn test_financial_and_gst_precision() {
    // 0.333 * ₹100.00 = ₹33.30 (3330 paise)
    assert_eq!(calc_line_amount_paise(333, 10_000).unwrap(), 3330);
    // Rounding boundary: 1500 milli * 333 paise = 499.5 -> rounds half-up to 500
    assert_eq!(calc_line_amount_paise(1500, 333).unwrap(), 500);
    // GST 9% (900 bps) on ₹1000.00 (100_000 paise) = ₹90.00 (9000 paise)
    assert_eq!(calc_tax_paise(100_000, 900).unwrap(), 9000);
    assert_eq!(calc_tax_paise(100_000, 0).unwrap(), 0);
    assert!(calc_line_amount_paise(-1, 100).is_err());

    assert_eq!(number_to_words_indian(0), "ZERO RUPEES ONLY");
    assert_eq!(number_to_words_indian(10_000), "ONE HUNDRED RUPEES ONLY");
    assert_eq!(
        number_to_words_indian(10_000_050),
        "ONE LAKH RUPEES AND FIFTY PAISE ONLY"
    );
    assert_eq!(number_to_words_indian(1_000_000_000), "ONE CRORE RUPEES ONLY");

    assert_eq!(validate_gst_number(" 22aaaaa0000a1z5 ").unwrap(), "22AAAAA0000A1Z5");
    assert!(validate_gst_number("INVALIDGST").is_err());
    assert_eq!(validate_gst_number("").unwrap(), "");
}

#[test]
fn test_ist_dates_and_calendar_validation() {
    assert!(parse_date_key("2024-02-29").is_ok()); // Leap year
    assert!(parse_date_key("2025-02-29").is_err()); // Non-leap year
    assert!(parse_date_key("2025-02-31").is_err());

    let start = ist_start_of_day_epoch_ms("2026-01-15").unwrap();
    let end = ist_end_exclusive_epoch_ms("2026-01-15").unwrap();
    assert_eq!(end - start, 86_400_000); // Exact 24h in IST
}

#[test]
fn test_auth_login_lockout_and_password_change() {
    let (_dir, _paths, conn) = setup_test_env();

    // Bootstrap account works with 6250 and flags must_change_password
    assert!(verify_password("6250", DEFAULT_BOOTSTRAP_ARGON2_HASH).unwrap());
    let sess = login(&conn, "business", "6250".into()).unwrap();
    assert!(sess.must_change_password);
    assert_eq!(sess.username, "business");
    assert!(require_session(&conn, &sess.token).is_ok());

    let st = auth_status(&conn, Some(&sess.token), true, None, vec![]).unwrap();
    assert!(st.authenticated);
    assert!(st.must_change_password);

    // Password change validation
    assert!(change_password(&conn, &sess.token, "6250".into(), "123".into()).is_err());
    assert!(change_password(&conn, &sess.token, "wrong".into(), "StrongPass1!".into()).is_err());
    change_password(&conn, &sess.token, "6250".into(), "StrongPass1!".into()).unwrap();

    let st2 = auth_status(&conn, Some(&sess.token), true, None, vec![]).unwrap();
    assert!(!st2.must_change_password);

    // Logout invalidates token
    logout(&conn, &sess.token).unwrap();
    assert!(require_session(&conn, &sess.token).is_err());

    // Progressive lockout after 5 wrong attempts
    for i in 1..=5 {
        let res = login(&conn, "business", "badpass".into());
        if i < 5 {
            assert!(matches!(res, Err(AppError::Unauthorized)));
        } else {
            assert!(matches!(res, Err(AppError::AccountLocked { .. })));
        }
    }
    // Even valid password fails while locked
    assert!(matches!(
        login(&conn, "business", "StrongPass1!".into()),
        Err(AppError::AccountLocked { .. })
    ));

    // Verify Argon2 hash generation round-trip
    let h = hash_password("AnotherSecret99").unwrap();
    assert!(verify_password("AnotherSecret99", &h).unwrap());
}

#[test]
fn test_ledger_balance_invariant_idempotency_and_cashflow() {
    let (_dir, _paths, mut conn) = setup_test_env();

    let c = customers::create_customer(
        &mut conn,
        CreateCustomerInput {
            name: "Ramesh Traders".into(),
            phone: Some("9876543210".into()),
            business_name: Some("Ramesh Aqua".into()),
            gst_number: Some("29AAAAA0000A1Z5".into()),
            address: Some("Bengaluru".into()),
        },
    )
    .unwrap();

    // 1. SALE sent: 10 units * ₹100 + ₹50 transport = ₹1050 total, ₹250 paid inline -> due +₹800
    let (sale1, inserted1) = ledger::create_sale(
        &mut conn,
        CreateSaleInput {
            customer_id: c.id.clone(),
            sale_type: "sent".into(),
            items: vec![TransactionItemDto {
                name: "20L Jar".into(),
                qty_milli: 10_000,
                price_paise: 10_000,
            }],
            transportation_cost_paise: 5_000,
            paid_amount_paise: 25_000,
            date: Some("2026-11-20".into()),
            receipt_attachment_id: None,
            idempotency_key: "sale_key_001".into(),
        },
    )
    .unwrap();
    assert!(inserted1);
    assert_eq!(sale1.amount_paise, 105_000);

    // Replay with same idempotency key must NOT double-charge!
    let (sale1_dup, inserted_dup) = ledger::create_sale(
        &mut conn,
        CreateSaleInput {
            customer_id: c.id.clone(),
            sale_type: "sent".into(),
            items: vec![TransactionItemDto {
                name: "20L Jar".into(),
                qty_milli: 10_000,
                price_paise: 10_000,
            }],
            transportation_cost_paise: 5_000,
            paid_amount_paise: 25_000,
            date: Some("2026-11-20".into()),
            receipt_attachment_id: None,
            idempotency_key: "sale_key_001".into(),
        },
    )
    .unwrap();
    assert!(!inserted_dup);
    assert_eq!(sale1_dup.id, sale1.id);

    // 2. SALE received (purchase): ₹300, ₹100 paid inline -> due -₹200 => net due ₹600
    ledger::create_sale(
        &mut conn,
        CreateSaleInput {
            customer_id: c.id.clone(),
            sale_type: "received".into(),
            items: vec![TransactionItemDto {
                name: "Empty Cans".into(),
                qty_milli: 3_000,
                price_paise: 10_000,
            }],
            transportation_cost_paise: 0,
            paid_amount_paise: 10_000,
            date: Some("2026-11-21".into()),
            receipt_attachment_id: None,
            idempotency_key: "sale_key_002".into(),
        },
    )
    .unwrap();

    // 3. PAYMENT received: ₹400 via UPI -> due ₹200
    ledger::create_payment(
        &mut conn,
        CreatePaymentInput {
            customer_id: c.id.clone(),
            payment_type: "received".into(),
            payment_method: "upi".into(),
            amount_paise: 40_000,
            date: Some("2026-11-22".into()),
            notes: Some("UPI part payment".into()),
            receipt_attachment_id: None,
            idempotency_key: "pay_key_001".into(),
        },
    )
    .unwrap();

    // 4. PAYMENT sent (tests Web defect #1 parity): ₹50 via cash -> due ₹250
    ledger::create_payment(
        &mut conn,
        CreatePaymentInput {
            customer_id: c.id.clone(),
            payment_type: "sent".into(),
            payment_method: "cash".into(),
            amount_paise: 5_000,
            date: Some("2026-11-23".into()),
            notes: Some("Refund adjustment".into()),
            receipt_attachment_id: None,
            idempotency_key: "pay_key_002".into(),
        },
    )
    .unwrap();

    let detail = customers::get_customer_detail(&conn, &c.id).unwrap();
    assert_eq!(detail.customer.current_due_paise, 25_000);
    assert_eq!(detail.financials.current_balance_paise, 25_000);
    assert_eq!(customers::count_balance_mismatches(&conn).unwrap(), 0);

    let pay_page = ledger::list_payments_with_summary(&conn, Some(&c.id), 1, 25).unwrap();
    // Receipts = 25_000 (inline sale sent) + 40_000 = 65_000
    // Disbursements = 10_000 (inline sale received) + 5_000 (payment sent) = 15_000
    assert_eq!(pay_page.summary.total_receipts_paise, 65_000);
    assert_eq!(pay_page.summary.total_disbursements_paise, 15_000);
    assert_eq!(pay_page.summary.net_cashflow_paise, 50_000);

    // Advanced analytics matches both 'paid' and 'sent'
    let adv = analytics::get_advanced_analytics(&conn, "yearly").unwrap();
    assert_eq!(adv.total_payments_received_paise, 65_000);
    assert_eq!(adv.total_payments_given_paise, 15_000);
}

#[test]
fn test_inventory_concurrency_and_negative_rejection() {
    let (_dir, _paths, mut conn) = setup_test_env();

    let item = inventory::create_inventory_item(
        &mut conn,
        CreateStockItemInput {
            name: "Preform 20L".into(),
            sku: "PF-20L".into(),
            category: Some("Raw".into()),
            unit: "Kg".into(),
            minimum_stock_milli: 50_000,
        },
    )
    .unwrap();
    assert_eq!(item.version, 1);

    let after_in = inventory::stock_in(
        &mut conn,
        StockMovementInput {
            item_id: item.id.clone(),
            quantity_milli: 100_000,
            reason: "PURCHASE".into(),
            notes: Some("Batch 1".into()),
            expected_version: Some(1),
        },
    )
    .unwrap();
    assert_eq!(after_in.current_stock_milli, 100_000);
    assert_eq!(after_in.version, 2);

    // Stale expected_version = 1 must conflict
    let stale = inventory::stock_out(
        &mut conn,
        StockMovementInput {
            item_id: item.id.clone(),
            quantity_milli: 10_000,
            reason: "CONSUMPTION".into(),
            notes: None,
            expected_version: Some(1),
        },
    );
    assert!(matches!(stale, Err(AppError::Conflict(_))));

    // Negative stock rejection
    let overdraw = inventory::stock_out(
        &mut conn,
        StockMovementInput {
            item_id: item.id.clone(),
            quantity_milli: 150_000,
            reason: "SALE".into(),
            notes: None,
            expected_version: Some(2),
        },
    );
    assert!(matches!(overdraw, Err(AppError::InsufficientStock(_))));

    // Valid stock out
    let after_out = inventory::stock_out(
        &mut conn,
        StockMovementInput {
            item_id: item.id.clone(),
            quantity_milli: 60_000,
            reason: "CONSUMPTION".into(),
            notes: None,
            expected_version: Some(2),
        },
    )
    .unwrap();
    assert_eq!(after_out.current_stock_milli, 40_000); // below 50_000 min -> low stock

    let page = inventory::get_inventory_page(&conn, None, None, None).unwrap();
    assert_eq!(page.kpis.low_stock, 1);
    assert_eq!(page.kpis.todays_consumption_milli, 60_000);
}

#[test]
fn test_labour_payroll_history_and_vehicles() {
    let (_dir, _paths, mut conn) = setup_test_env();

    let sid = labour::create_labour_staff(
        &mut conn,
        CreateLabourInput {
            name: "Suresh Kumar".into(),
            role: "Plant Operator".into(),
            salary_paise: 60_000, // ₹600/day
            phone: Some("9998887776".into()),
        },
    )
    .unwrap();

    // Mark historical attendance (>90 days ago) — must NEVER be purged
    labour::mark_attendance(
        &mut conn,
        MarkAttendanceInput {
            date: "2025-01-10".into(),
            records: vec![AttendanceItemInput {
                labour_id: sid.clone(),
                status: "present".into(),
            }],
        },
    )
    .unwrap();
    labour::mark_attendance(
        &mut conn,
        MarkAttendanceInput {
            date: "2025-01-11".into(),
            records: vec![AttendanceItemInput {
                labour_id: sid.clone(),
                status: "half_day".into(),
            }],
        },
    )
    .unwrap();
    // Earned = 600 + 300 = ₹900 (90_000 paise)
    labour::pay_labour(
        &mut conn,
        PayLabourInput {
            labour_id: sid.clone(),
            amount_paise: 40_000,
            notes: Some("Cash".into()),
            paid_at: Some("2025-01-12".into()),
        },
    )
    .unwrap();
    labour::update_advance(
        &mut conn,
        UpdateAdvanceInput {
            labour_id: sid.clone(),
            month: "2025-01".into(),
            amount_paise: 10_000,
        },
    )
    .unwrap();

    let list = labour::get_labour_list(&conn, None, Some("2025-01-10"), Some("2025-01"), None, None).unwrap();
    assert_eq!(list.staff.len(), 1);
    let s = &list.staff[0];
    assert_eq!(s.lifetime_earned_paise, 90_000);
    assert_eq!(s.total_paid_paise, 40_000);
    assert_eq!(s.advance_paise, 10_000);
    assert_eq!(s.due_paise, 40_000);

    // Vehicle plate normalization & deduplication
    let v = labour::create_vehicle(
        &mut conn,
        CreateVehicleInput {
            owner_name: "Aqua Fleet".into(),
            vehicle_number: "ka 05 mn 4321".into(),
        },
    )
    .unwrap();
    assert_eq!(v.vehicle_number, "KA05MN4321");
    assert!(matches!(
        labour::create_vehicle(
            &mut conn,
            CreateVehicleInput {
                owner_name: "Other".into(),
                vehicle_number: "KA05MN4321".into(),
            }
        ),
        Err(AppError::Conflict(_))
    ));
}

#[test]
fn test_attachments_security_dedup_and_reconcile() {
    let (_dir, paths, conn) = setup_test_env();

    // Minimal valid 1x1 PNG
    let valid_png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
        0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
        0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89,
        0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54,
        0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01,
        0x0D, 0x0A, 0x2D, 0xB4,
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44,
        0xAE, 0x42, 0x60, 0x82,
    ];

    // Blocked executable extension & spoofed bytes rejected
    assert!(sanitize_filename("evil.exe").is_err());
    assert!(detect_allowed_magic(b"#!/bin/sh\nrm -rf /").is_err());

    // Oversized file rejected
    let too_big = vec![0x25u8; MAX_ATTACHMENT_BYTES + 1];
    assert!(store_attachment_bytes(&conn, &paths, "big.pdf", &too_big).is_err());

    // Store valid PNG twice -> deduplicates cleanly
    let att1 = store_attachment_bytes(&conn, &paths, "../receipt.png", &valid_png).unwrap();
    let att2 = store_attachment_bytes(&conn, &paths, "copy.png", &valid_png).unwrap();
    assert_eq!(att1.id, att2.id);
    assert!(att1.file_exists);

    let prev = get_attachment_preview(&conn, &paths, &att1.id, false).unwrap();
    assert!(prev.data_url.starts_with("data:image/png;base64,"));

    // Orphan file + abandoned staging file moved to quarantine on startup reconcile
    fs::write(paths.staging_dir.join("interrupted.tmp"), b"partial").unwrap();
    let orphan_dir = paths.objects_dir.join("ff");
    fs::create_dir_all(&orphan_dir).unwrap();
    fs::write(orphan_dir.join("untracked.png"), b"orphan").unwrap();

    let warnings = reconcile_attachments(&conn, &paths).unwrap();
    assert_eq!(warnings.len(), 2);
    assert!(!paths.staging_dir.join("interrupted.tmp").exists());
    assert!(!orphan_dir.join("untracked.png").exists());
}

#[test]
fn test_backup_restore_tamper_detection_and_corruption_safety() {
    let (dir, paths, mut conn) = setup_test_env();

    customers::create_customer(
        &mut conn,
        CreateCustomerInput {
            name: "Backup Test Client".into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
        },
    )
    .unwrap();

    let bkp = create_backup(&conn, &paths, None, "test1").unwrap();
    assert!(bkp.manifest_valid);
    assert_eq!(list_backups(&paths, None).unwrap().len(), 1);

    // Modify live DB after backup
    customers::create_customer(
        &mut conn,
        CreateCustomerInput {
            name: "Post Backup Client".into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
        },
    )
    .unwrap();

    // Close live connection before restore swap (matches AppState::restore_from_backup_folder)
    drop(conn);

    // Restore valid backup
    let bkp_path = std::path::PathBuf::from(&bkp.path);
    let pre_dir = validate_and_restore_backup(&paths, &bkp_path).unwrap();
    assert!(pre_dir.exists());

    // Reopen connection: Post Backup Client must be gone, Backup Test Client retained
    let reopened = open_connection(&paths.db_path).unwrap();
    let custs = customers::list_customers(
        &reopened,
        &CustomerListFilter {
            has_due: None,
            search: None,
            start_date: None,
            end_date: None,
            selector: Some(true),
            page: None,
            limit: None,
        },
    )
    .unwrap();
    assert_eq!(custs.total, 1);
    assert_eq!(custs.data[0].name, "Backup Test Client");
    drop(reopened);

    // Tamper backup DB -> restore MUST fail verification without touching live DB
    fs::write(bkp_path.join("aquasync.db"), b"TAMPERED_CORRUPT_DATA").unwrap();
    assert!(validate_and_restore_backup(&paths, &bkp_path).is_err());

    // Simulate live DB corruption on a fresh AppState -> must NOT delete/overwrite DB!
    let corrupt_dir = dir.path().join("corrupt_test");
    let c_paths = DbPaths::from_data_dir(corrupt_dir.clone()).unwrap();
    fs::write(&c_paths.db_path, b"NOT A SQLITE FILE AT ALL").unwrap();
    let state = AppState::initialize(corrupt_dir).unwrap();
    assert!(!*state.db_integrity_ok.lock().unwrap());
    // File preserved intact for manual recovery
    assert_eq!(fs::read(&c_paths.db_path).unwrap(), b"NOT A SQLITE FILE AT ALL");
}

#[test]
fn test_business_profile_exports_and_gst_invoice_pdf() {
    let (_dir, _paths, mut conn) = setup_test_env();

    let (prof, changes) = business::update_business_profile(
        &mut conn,
        UpdateBusinessProfileInput {
            name: Some("Himalaya Aqua Tech".into()),
            phone: Some("+91 9876543210".into()),
            address: Some("Industrial Area, Bengaluru".into()),
            gst_number: Some("29ABCDE1234F1Z5".into()),
            invoice_description: Some("Packaged Water".into()),
            cgst_bps: Some(900),
            sgst_bps: Some(900),
            igst_bps: Some(0),
            bank_name: Some("SBI".into()),
            bank_branch: Some("MG Road".into()),
            bank_account: Some("1234567890".into()),
            bank_ifsc: Some("SBIN0001234".into()),
            theme: Some("light".into()),
            auto_backup_enabled: None,
            backup_dir: None,
            backup_retention_days: None,
        },
    )
    .unwrap();
    assert!(changes >= 4);
    assert_eq!(prof.gst_number, "29ABCDE1234F1Z5");

    let c = customers::create_customer(
        &mut conn,
        CreateCustomerInput {
            name: "Metro Hotel".into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
        },
    )
    .unwrap();
    ledger::create_sale(
        &mut conn,
        CreateSaleInput {
            customer_id: c.id.clone(),
            sale_type: "sent".into(),
            items: vec![TransactionItemDto {
                name: "Mineral Water Case".into(),
                qty_milli: 5_000,
                price_paise: 15_000,
            }],
            transportation_cost_paise: 0,
            paid_amount_paise: 0,
            date: None,
            receipt_attachment_id: None,
            idempotency_key: "exp_sale_1".into(),
        },
    )
    .unwrap();

    let cust_xlsx = exports::export_customers_xlsx(
        &conn,
        &CustomerListFilter {
            has_due: None,
            search: None,
            start_date: None,
            end_date: None,
            selector: None,
            page: None,
            limit: None,
        },
    )
    .unwrap();
    assert!(cust_xlsx.size_bytes > 500);

    let tx_filter = TransactionFilter {
        customer_id: Some(c.id.clone()),
        start_date: None,
        end_date: None,
        only_payments: None,
        category: None,
        page: None,
        limit: None,
    };
    let tx_xlsx = exports::export_transactions_xlsx(&conn, &tx_filter).unwrap();
    assert!(tx_xlsx.size_bytes > 500);
    let tx_pdf = exports::export_transactions_pdf(&conn, &tx_filter).unwrap();
    assert!(tx_pdf.size_bytes > 500);

    let (inv_pdf, inv_rec) = exports::generate_invoice_pdf(
        &mut conn,
        GenerateInvoiceInput {
            invoice_number: "INV-2026-001".into(),
            invoice_date: "2026-11-29".into(),
            dc_number: "DC-11".into(),
            order_number: "ORD-22".into(),
            vehicle_number: "KA01AB1234".into(),
            waybill_number: "WB-99".into(),
            customer_id: Some(c.id),
            customer_name: "Metro Hotel".into(),
            customer_business_name: "Metro Hospitality".into(),
            customer_addr1: "100 Brigade Rd".into(),
            customer_addr2: "Bengaluru 560001".into(),
            customer_gst: "29ZZZZZ9999Z1Z9".into(),
            bdesc: "".into(),
            cgst_bps: 900,
            sgst_bps: 900,
            igst_bps: 0,
            bank_name: "SBI".into(),
            bank_branch: "MG Road".into(),
            bank_account: "1234567890".into(),
            bank_ifsc: "SBIN0001234".into(),
            products: vec![InvoiceProductLine {
                desc: "20L Dispenser Jar".into(),
                hsn: "2201".into(),
                qty_milli: 10_000,
                rate_paise: 10_000,
            }],
        },
    )
    .unwrap();
    assert_eq!(inv_rec.subtotal_paise, 100_000);
    assert_eq!(inv_rec.cgst_paise, 9_000);
    assert_eq!(inv_rec.sgst_paise, 9_000);
    assert_eq!(inv_rec.grand_total_paise, 118_000);
    assert!(inv_pdf.size_bytes > 800);
    assert_eq!(exports::list_invoices(&conn, 10).unwrap().len(), 1);
}
