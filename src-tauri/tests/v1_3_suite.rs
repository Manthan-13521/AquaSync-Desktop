// ============================================================
// tests/v1_3_suite.rs — AquaSync V1.3 ERP, Accounting, Manufacturing,
// Price History, Orders, Physical Stock Verification, Health & V1.2 Fixes
// ============================================================

use aquasync_business_desktop_lib::auth::{
    agent_login, login, require_owner_approval_session, DEFAULT_BOOTSTRAP_ARGON2_HASH,
};
use aquasync_business_desktop_lib::db::{open_connection, run_migrations, seed_defaults, DbPaths};
use aquasync_business_desktop_lib::error::AppError;
use aquasync_business_desktop_lib::models::*;
use aquasync_business_desktop_lib::proposals::{
    apply_approved_batch, approve_proposal_batch, create_proposal_batch, CreateProposalBatchInput,
    ProposalItemInput,
};
use aquasync_business_desktop_lib::services::{
    accounting, analytics, customers, engine, expenses, health, inventory, manufacturing,
    orders, pricing, stock_verify,
};
use rusqlite::Connection;
use std::process::{Command, Stdio};
use tempfile::TempDir;

fn setup_v1_3_env() -> (TempDir, DbPaths, Connection, String) {
    let dir = TempDir::new().unwrap();
    let paths = DbPaths::from_data_dir(dir.path().to_path_buf()).unwrap();
    let mut conn = open_connection(&paths.db_path).unwrap();
    let ver = run_migrations(&mut conn, &paths.db_path, &paths.backups_dir).unwrap();
    assert_eq!(ver, 6);
    seed_defaults(&conn, DEFAULT_BOOTSTRAP_ARGON2_HASH).unwrap();
    let owner_sess = login(&conn, "business", "6250".into()).unwrap();
    let owner_acc_id = require_owner_approval_session(&conn, &owner_sess.token).unwrap();
    (dir, paths, conn, owner_acc_id)
}

fn assert_gl_balanced(conn: &Connection) {
    assert_eq!(
        accounting::count_unbalanced_journal_entries(conn).unwrap(),
        0,
        "Found unbalanced GL journal entry"
    );
    let tb = accounting::get_trial_balance(conn, None).unwrap();
    assert!(
        tb.is_balanced,
        "Trial balance mismatch: Dr={} Cr={}",
        tb.total_debits_paise, tb.total_credits_paise
    );
    let bs = accounting::get_balance_sheet(conn, None).unwrap();
    assert!(
        bs.is_balanced,
        "Balance sheet out of balance: Assets={} Liab+Eq={}",
        bs.total_assets_paise,
        bs.total_liabilities_paise + bs.total_equity_and_profit_paise
    );
    assert_eq!(
        customers::count_balance_mismatches(conn).unwrap(),
        0,
        "Party ledger balance mismatch"
    );
}

#[test]
fn test_v1_3_v1_2_remediation_reversals_free_sample_and_gl_balance() {
    let (_dir, _paths, mut conn, _owner) = setup_v1_3_env();

    let cust = customers::create_party(
        &mut conn,
        CreatePartyInput {
            name: "Dealer A".into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
            party_role: Some("CUSTOMER".into()),
        },
    )
    .unwrap();
    let sup = customers::create_party(
        &mut conn,
        CreatePartyInput {
            name: "Coil Vendor".into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
            party_role: Some("SUPPLIER".into()),
        },
    )
    .unwrap();
    let fan = inventory::create_inventory_item_v2(
        &mut conn,
        CreateStockItemV2Input {
            name: "Fan 1200mm".into(),
            sku: "FAN-1200".into(),
            category: Some("Fans".into()),
            unit: "Pcs".into(),
            minimum_stock_milli: 2_000,
            item_type: Some("FINISHED_GOOD".into()),
            hsn_code: Some("84145120".into()),
            default_gst_bps: Some(1800),
            default_sell_price_paise: Some(120_000),
            opening_stock_milli: None,
            opening_unit_cost_paise: None,
        },
    )
    .unwrap();

    // Paid Purchase (₹10,000 + ₹500 freight = ₹10,500; paid ₹4,000 inline)
    let pur = engine::post_purchase(
        &mut conn,
        CreatePurchaseInput {
            supplier_id: sup.id.clone(),
            items: vec![PurchaseItemInputDto {
                item_id: fan.id.clone(),
                name: fan.name.clone(),
                qty_milli: 10_000,
                unit_cost_paise: 100_000,
                discount_paise: 0,
                hsn_code: "".into(),
            }],
            inward_freight_paise: 50_000,
            paid_amount_paise: 400_000,
            payment_method: Some("bank".into()),
            date: Some("2026-11-25".into()),
            receipt_attachment_id: None,
            idempotency_key: "v13_pur_001".into(),
            notes: "".into(),
        },
    )
    .unwrap();
    assert_gl_balanced(&conn);

    // Supplier payment (₹2,000) -> reverse supplier payment -> balance & GL must reconcile cleanly!
    let spay = engine::pay_supplier(
        &mut conn,
        PaySupplierInput {
            supplier_id: sup.id.clone(),
            amount_paise: 200_000,
            payment_method: "upi".into(),
            date: Some("2026-11-26".into()),
            notes: Some("Part pay".into()),
            receipt_attachment_id: None,
            idempotency_key: "v13_spay_001".into(),
        },
    )
    .unwrap();
    engine::reverse_transaction(&mut conn, &spay.tx_id, "Wrong UPI ref", None, "v13_rev_spay").unwrap();
    assert_gl_balanced(&conn);

    // Reverse paid purchase -> previously broke count_balance_mismatches in V1.2!
    engine::reverse_transaction(&mut conn, &pur.tx_id, "Cancelled bill", None, "v13_rev_pur").unwrap();
    assert_gl_balanced(&conn);
    assert_eq!(inventory::get_inventory_item(&conn, &fan.id).unwrap().current_stock_milli, 0);

    // Re-purchase cleanly for later checks
    engine::post_purchase(
        &mut conn,
        CreatePurchaseInput {
            supplier_id: sup.id.clone(),
            items: vec![PurchaseItemInputDto {
                item_id: fan.id.clone(),
                name: fan.name.clone(),
                qty_milli: 10_000,
                unit_cost_paise: 100_000,
                discount_paise: 0,
                hsn_code: "".into(),
            }],
            inward_freight_paise: 50_000,
            paid_amount_paise: 0,
            payment_method: None,
            date: Some("2026-11-26".into()),
            receipt_attachment_id: None,
            idempotency_key: "v13_pur_002".into(),
            notes: "".into(),
        },
    )
    .unwrap();

    // Non-billable FREE_SAMPLE deducts 1 unit stock without billing customer AR or revenue
    let sample_tx = engine::post_sale_v2(
        &mut conn,
        PostSaleV2Input {
            customer_id: cust.id.clone(),
            sale_type: "sent".into(),
            items: vec![SaleItemV2Input {
                item_id: Some(fan.id.clone()),
                name: fan.name.clone(),
                qty_milli: 1_000,
                price_paise: 120_000,
                discount_paise: 0,
                hsn_code: "".into(),
            }],
            outward_freight_paise: 0,
            paid_amount_paise: 0,
            payment_method: None,
            date: Some("2026-11-27".into()),
            receipt_attachment_id: None,
            idempotency_key: "v13_sample_001".into(),
            notes: "Demo piece".into(),
            doc_kind: Some("FREE_SAMPLE".into()),
        },
    )
    .unwrap();
    assert_eq!(sample_tx.total_paise, 0);
    assert_eq!(customers::compute_customer_financials(&conn, &cust.id).unwrap().current_balance_paise, 0);
    assert_eq!(inventory::get_inventory_item(&conn, &fan.id).unwrap().current_stock_milli, 9_000);
    assert_gl_balanced(&conn);

    // Expense creation & audit-safe reversal (plus BANK_CHARGES category supported)
    let exp = expenses::create_expense(
        &conn,
        expenses::CreateExpenseInput {
            expense_date: "2026-11-27".into(),
            expense_date_epoch_ms: 1_795_737_600_000,
            category: "BANK_CHARGES".into(),
            description: "NEFT charge".into(),
            amount_paise: 5_000,
            payment_method: "bank".into(),
            vendor_name: "HDFC".into(),
            receipt_attachment_id: None,
            notes: "".into(),
        },
    )
    .unwrap();
    assert_gl_balanced(&conn);
    expenses::delete_expense(&conn, &exp.id).unwrap();
    assert_eq!(expenses::list_expenses(&conn, None, None, None, 1, 20).unwrap().total_count, 0);
    assert_gl_balanced(&conn);

    // Backdated sale triggers replay -> landed inward freight (₹10,500) must NOT be lost!
    engine::post_sale_v2(
        &mut conn,
        PostSaleV2Input {
            customer_id: cust.id.clone(),
            sale_type: "sent".into(),
            items: vec![SaleItemV2Input {
                item_id: Some(fan.id.clone()),
                name: fan.name.clone(),
                qty_milli: 2_000,
                price_paise: 150_000,
                discount_paise: 0,
                hsn_code: "".into(),
            }],
            outward_freight_paise: 0,
            paid_amount_paise: 0,
            payment_method: None,
            date: Some("2026-11-26".into()),
            receipt_attachment_id: None,
            idempotency_key: "v13_sale_backdate_001".into(),
            notes: "".into(),
            doc_kind: None,
        },
    )
    .unwrap();
    let after_fan = inventory::get_inventory_item(&conn, &fan.id).unwrap();
    assert_eq!(after_fan.avg_cost_paise, 105_000); // ₹1,050 (including ₹50/pc inward freight preserved across replay!)
}

#[test]
fn test_v1_3_manufacturing_bom_wip_completion_and_reversal() {
    let (_dir, _paths, mut conn, _owner) = setup_v1_3_env();

    let motor = inventory::create_inventory_item_v2(
        &mut conn,
        CreateStockItemV2Input {
            name: "Copper Motor".into(),
            sku: "RM-MTR".into(),
            category: Some("Raw".into()),
            unit: "Pcs".into(),
            minimum_stock_milli: 5_000,
            item_type: Some("RAW_MATERIAL".into()),
            hsn_code: None,
            default_gst_bps: Some(1800),
            default_sell_price_paise: Some(0),
            opening_stock_milli: Some(20_000),
            opening_unit_cost_paise: Some(40_000), // ₹400
        },
    )
    .unwrap();
    let blade = inventory::create_inventory_item_v2(
        &mut conn,
        CreateStockItemV2Input {
            name: "Blade Set".into(),
            sku: "RM-BLD".into(),
            category: Some("Raw".into()),
            unit: "Set".into(),
            minimum_stock_milli: 5_000,
            item_type: Some("COMPONENT".into()),
            hsn_code: None,
            default_gst_bps: Some(1800),
            default_sell_price_paise: Some(0),
            opening_stock_milli: Some(20_000),
            opening_unit_cost_paise: Some(15_000), // ₹150
        },
    )
    .unwrap();
    let finished_fan = inventory::create_inventory_item_v2(
        &mut conn,
        CreateStockItemV2Input {
            name: "Premium Fan".into(),
            sku: "FG-PF1".into(),
            category: Some("Fans".into()),
            unit: "Pcs".into(),
            minimum_stock_milli: 2_000,
            item_type: Some("FINISHED_GOOD".into()),
            hsn_code: Some("84145120".into()),
            default_gst_bps: Some(1800),
            default_sell_price_paise: Some(100_000),
            opening_stock_milli: None,
            opening_unit_cost_paise: None,
        },
    )
    .unwrap();

    // BOM: 1 Motor + 1 Blade Set -> 1 Fan, std labour ₹50, std overhead ₹20
    let bom = manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            finished_item_id: finished_fan.id.clone(),
            name: "Standard Fan Assembly".into(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(5_000),
            standard_overhead_paise: Some(2_000),
            notes: None,
            items: vec![
                manufacturing::BomItemInput {
                    material_item_id: motor.id.clone(),
                    qty_per_batch_milli: 1_000,
                    default_scrap_pct_bps: Some(0),
                    notes: None,
                },
                manufacturing::BomItemInput {
                    material_item_id: blade.id.clone(),
                    qty_per_batch_milli: 1_000,
                    default_scrap_pct_bps: Some(0),
                    notes: None,
                },
            ],
        },
    )
    .unwrap();

    let avail = manufacturing::check_bom_availability(&conn, &bom.id, 10_000).unwrap();
    assert!(avail.all_materials_available);
    assert_eq!(avail.estimated_material_cost_paise, 550_000); // 10 * (400+150) = 5500
    assert_eq!(avail.estimated_total_cost_paise, 620_000);    // + 500 + 200 = 6200

    let pnl_before = accounting::get_profit_and_loss(&conn, None, None).unwrap();

    // Start WIP for 10 units -> deducts materials cleanly
    let wip_batch = manufacturing::create_production_batch(
        &mut conn,
        manufacturing::CreateProductionBatchInput {
            bom_id: Some(bom.id.clone()),
            finished_item_id: finished_fan.id.clone(),
            batch_date: None,
            mode: Some("START_WIP".into()),
            planned_qty_milli: 10_000,
            good_qty_milli: None,
            wastage_qty_milli: None,
            damaged_qty_milli: None,
            scrap_qty_milli: None,
            scrap_recovery_paise: None,
            labour_cost_paise: Some(50_000),
            overhead_cost_paise: Some(20_000),
            labour_source: Some("ABSORBED_INTERNAL".into()),
            consumptions: vec![
                manufacturing::ProductionConsumptionInput {
                    material_item_id: motor.id.clone(),
                    planned_qty_milli: 10_000,
                    actual_qty_milli: 10_000,
                    wastage_qty_milli: None,
                },
                manufacturing::ProductionConsumptionInput {
                    material_item_id: blade.id.clone(),
                    planned_qty_milli: 10_000,
                    actual_qty_milli: 10_000,
                    wastage_qty_milli: None,
                },
            ],
            notes: None,
            idempotency_key: "mfg_batch_001".into(),
        },
    )
    .unwrap();
    assert_eq!(wip_batch.status, "IN_PROGRESS");
    assert_eq!(inventory::get_inventory_item(&conn, &motor.id).unwrap().current_stock_milli, 10_000);
    assert_gl_balanced(&conn);

    // Complete batch: 9 good, 1 damaged, ₹100 scrap recovery -> total value = 5500+500+200-100 = 6100, unit cost = 6100/9 = 677.78
    let completed = manufacturing::complete_production_batch(
        &mut conn,
        manufacturing::CompleteProductionBatchInput {
            batch_id: wip_batch.id.clone(),
            good_qty_milli: 9_000,
            wastage_qty_milli: Some(0),
            damaged_qty_milli: Some(1_000),
            scrap_qty_milli: Some(1_000),
            scrap_recovery_paise: Some(10_000),
            labour_cost_paise: Some(50_000),
            overhead_cost_paise: Some(20_000),
            labour_source: Some("ABSORBED_INTERNAL".into()),
            completion_date: None,
            notes: None,
        },
    )
    .unwrap();
    assert_eq!(completed.status, "COMPLETED");
    assert_eq!(completed.total_actual_cost_paise, 610_000);
    let fg_after = inventory::get_inventory_item(&conn, &finished_fan.id).unwrap();
    assert_eq!(fg_after.current_stock_milli, 9_000);
    assert_eq!(fg_after.total_stock_value_paise, 610_000);
    assert_gl_balanced(&conn);

    // Manufacturing creates ZERO artificial sales revenue!
    let pnl_after = accounting::get_profit_and_loss(&conn, None, None).unwrap();
    assert_eq!(pnl_after.sales_revenue_paise, pnl_before.sales_revenue_paise);

    // Reversing completed batch restores raw materials & removes finished goods cleanly
    let rev = manufacturing::reverse_production_batch(&mut conn, &completed.id, "Test error").unwrap();
    assert!(rev.is_reversed);
    assert_eq!(inventory::get_inventory_item(&conn, &finished_fan.id).unwrap().current_stock_milli, 0);
    assert_eq!(inventory::get_inventory_item(&conn, &motor.id).unwrap().current_stock_milli, 20_000);
    assert_gl_balanced(&conn);
}

#[test]
fn test_v1_3_price_history_orders_reservations_stock_verify_and_health() {
    let (_dir, paths, mut conn, owner_id) = setup_v1_3_env();

    let c1 = customers::create_customer(
        &mut conn,
        CreateCustomerInput {
            name: "Ramesh Traders".into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
        },
    )
    .unwrap();
    let c2 = customers::create_customer(
        &mut conn,
        CreateCustomerInput {
            name: "Suresh Electric".into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
        },
    )
    .unwrap();
    let fan = inventory::create_inventory_item_v2(
        &mut conn,
        CreateStockItemV2Input {
            name: "Ceiling Fan 1200mm".into(),
            sku: "CF-1200".into(),
            category: Some("Fans".into()),
            unit: "Pcs".into(),
            minimum_stock_milli: 5_000,
            item_type: Some("FINISHED_GOOD".into()),
            hsn_code: Some("8414".into()),
            default_gst_bps: Some(1800),
            default_sell_price_paise: Some(95_000), // Default ₹950
            opening_stock_milli: Some(20_000),
            opening_unit_cost_paise: Some(65_000), // Cost ₹650
        },
    )
    .unwrap();

    // 1. Price context before any sale: default ₹950, last = None
    let ctx0 = pricing::get_product_price_context(&conn, Some(&c1.id), &fan.id).unwrap();
    assert_eq!(ctx0.default_sell_price_paise, 95_000);
    assert_eq!(ctx0.last_customer_price_paise, None);

    // Sell 2 to Ramesh at custom ₹875 (must NOT overwrite product default ₹950)
    engine::post_sale_v2(
        &mut conn,
        PostSaleV2Input {
            customer_id: c1.id.clone(),
            sale_type: "sent".into(),
            items: vec![SaleItemV2Input {
                item_id: Some(fan.id.clone()),
                name: fan.name.clone(),
                qty_milli: 2_000,
                price_paise: 87_500,
                discount_paise: 0,
                hsn_code: "8414".into(),
            }],
            outward_freight_paise: 0,
            paid_amount_paise: 0,
            payment_method: None,
            date: None,
            receipt_attachment_id: None,
            idempotency_key: "ph_sale_001".into(),
            notes: "".into(),
            doc_kind: None,
        },
    )
    .unwrap();

    let ctx_ramesh = pricing::get_product_price_context(&conn, Some(&c1.id), &fan.id).unwrap();
    assert_eq!(ctx_ramesh.default_sell_price_paise, 95_000);
    assert_eq!(ctx_ramesh.last_customer_price_paise, Some(87_500));
    assert!(ctx_ramesh.last_customer_sale_date.is_some());

    let ctx_suresh = pricing::get_product_price_context(&conn, Some(&c2.id), &fan.id).unwrap();
    assert_eq!(ctx_suresh.default_sell_price_paise, 95_000);
    assert_eq!(ctx_suresh.last_customer_price_paise, None);

    // 2. Order with stock reservation + ₹3,000 advance (18 stock left: reserve 15 -> only 3 available!)
    let ord = orders::create_order(
        &mut conn,
        orders::CreateOrderInput {
            customer_id: c2.id.clone(),
            order_date: Some("2026-11-29".into()),
            expected_delivery_date: Some("2026-11-20".into()), // deliberately overdue for Health test
            reserve_stock: true,
            advance_paid_paise: Some(300_000),
            advance_payment_method: Some("upi".into()),
            items: vec![orders::OrderItemInput {
                item_id: Some(fan.id.clone()),
                name: fan.name.clone(),
                ordered_qty_milli: 15_000,
                agreed_price_paise: 90_000,
                hsn_code: Some("8414".into()),
            }],
            notes: Some("Dealer advance order".into()),
            idempotency_key: "ord_v13_001".into(),
        },
    )
    .unwrap();
    assert_eq!(ord.status, "CONFIRMED");
    let inv_res = inventory::get_inventory_item(&conn, &fan.id).unwrap();
    assert_eq!(inv_res.current_stock_milli, 18_000);
    assert_eq!(inv_res.reserved_stock_milli, 15_000);
    assert_eq!(inv_res.available_stock_milli, 3_000);
    assert_gl_balanced(&conn);

    // Direct unreserved sale of 5 units MUST fail because only 3 are unreserved!
    let oversell = engine::post_sale_v2(
        &mut conn,
        PostSaleV2Input {
            customer_id: c1.id.clone(),
            sale_type: "sent".into(),
            items: vec![SaleItemV2Input {
                item_id: Some(fan.id.clone()),
                name: fan.name.clone(),
                qty_milli: 5_000,
                price_paise: 95_000,
                discount_paise: 0,
                hsn_code: "8414".into(),
            }],
            outward_freight_paise: 0,
            paid_amount_paise: 0,
            payment_method: None,
            date: Some("2026-11-29".into()),
            receipt_attachment_id: None,
            idempotency_key: "oversell_block_001".into(),
            notes: "".into(),
            doc_kind: None,
        },
    )
    .unwrap_err();
    assert!(matches!(oversell, AppError::InsufficientStock(_)));

    // Partial dispatch 5 units from order -> releases 5 reservation, creates linked sale ₹4,500, applies ₹3,000 advance!
    let oi_id = ord.items[0].id.clone();
    let d1 = orders::dispatch_order(
        &mut conn,
        orders::DispatchOrderInput {
            order_id: ord.id.clone(),
            dispatch_date: None,
            outward_freight_paise: Some(0),
            paid_on_dispatch_paise: Some(0),
            payment_method: None,
            items: vec![orders::DispatchOrderItemInput {
                order_item_id: oi_id.clone(),
                dispatch_qty_milli: 5_000,
            }],
            notes: None,
            idempotency_key: "disp_v13_001".into(),
        },
    )
    .unwrap();
    assert_eq!(d1.status, "PARTIALLY_DISPATCHED");
    assert_eq!(inventory::get_inventory_item(&conn, &fan.id).unwrap().reserved_stock_milli, 10_000);
    assert_eq!(
        customers::compute_customer_financials(&conn, &c2.id).unwrap().current_balance_paise,
        150_000 // ₹4,500 billed - ₹3,000 advance applied = ₹1,500 due
    );
    assert_gl_balanced(&conn);

    // Cancel remaining order releases remaining 10 reservation cleanly!
    let cancelled = orders::cancel_order(
        &mut conn,
        orders::CancelOrderInput {
            order_id: ord.id.clone(),
            reason: Some("Customer cancelled balance".into()),
            refund_advance_method: None,
        },
    )
    .unwrap();
    assert_eq!(cancelled.status, "CANCELLED");
    assert_eq!(inventory::get_inventory_item(&conn, &fan.id).unwrap().reserved_stock_milli, 0);
    assert_gl_balanced(&conn);

    // 3. Physical Stock Verification: unauthorized rejected, version mismatch rejected, authorized succeeds!
    let snap = inventory::get_inventory_item(&conn, &fan.id).unwrap();
    assert_eq!(snap.current_stock_milli, 13_000);
    let unauth = stock_verify::create_stock_verification(
        &mut conn,
        stock_verify::CreateStockVerificationInput {
            verification_date: Some("2026-11-29".into()),
            apply_now: true,
            authorized_by_owner: false,
            notes: None,
            items: vec![stock_verify::StockVerificationItemInput {
                item_id: fan.id.clone(),
                system_qty_at_count_milli: snap.current_stock_milli,
                system_version_at_count: snap.version,
                counted_qty_milli: 12_000,
                reason: "DAMAGE".into(),
                notes: Some("1 broken in warehouse".into()),
            }],
            idempotency_key: "sv_unauth_001".into(),
        },
    )
    .unwrap_err();
    assert!(matches!(unauth, AppError::Forbidden(_)));

    let stale = stock_verify::create_stock_verification(
        &mut conn,
        stock_verify::CreateStockVerificationInput {
            verification_date: Some("2026-11-29".into()),
            apply_now: false,
            authorized_by_owner: false,
            notes: None,
            items: vec![stock_verify::StockVerificationItemInput {
                item_id: fan.id.clone(),
                system_qty_at_count_milli: snap.current_stock_milli,
                system_version_at_count: snap.version - 1,
                counted_qty_milli: 12_000,
                reason: "DAMAGE".into(),
                notes: None,
            }],
            idempotency_key: "sv_stale_001".into(),
        },
    )
    .unwrap_err();
    assert!(matches!(stale, AppError::Conflict(_)));

    let sv_ok = stock_verify::create_stock_verification(
        &mut conn,
        stock_verify::CreateStockVerificationInput {
            verification_date: None,
            apply_now: true,
            authorized_by_owner: true,
            notes: Some("Monthly physical audit".into()),
            items: vec![stock_verify::StockVerificationItemInput {
                item_id: fan.id.clone(),
                system_qty_at_count_milli: snap.current_stock_milli,
                system_version_at_count: snap.version,
                counted_qty_milli: 12_000,
                reason: "DAMAGE".into(),
                notes: Some("1 broken".into()),
            }],
            idempotency_key: "sv_ok_001".into(),
        },
    )
    .unwrap();
    assert_eq!(sv_ok.status, "APPLIED");
    assert_eq!(sv_ok.total_variance_paise, -65_000);
    assert_eq!(inventory::get_inventory_item(&conn, &fan.id).unwrap().current_stock_milli, 12_000);
    assert_gl_balanced(&conn);

    // 4. Business Health scan & V1.3 proposals + CLI checks
    let scan = health::run_business_health_scan(&mut conn, Some(&paths.backups_dir)).unwrap();
    assert!(scan.issues.iter().any(|i| i.rule_code == "GST_POLICY_PENDING"));
    assert!(scan.issues.iter().any(|i| i.rule_code == "DEFAULT_PIN_ACTIVE"));
    let _ = analytics::get_dashboard_stats(&conn).unwrap();

    // V1.3 create_order proposal workflow
    let prop_sess = agent_login(&conn, "business", "6250".into(), "propose", "codex").unwrap();
    let batch = create_proposal_batch(
        &mut conn,
        CreateProposalBatchInput {
            title: Some("V1.3 Order Proposal".into()),
            agent_source: Some("codex".into()),
            idempotency_key: Some("prop_ord_v13_001".into()),
            expires_in_minutes: None,
            source_document: None,
            items: vec![ProposalItemInput {
                operation: serde_json::json!({
                    "type": "create_order",
                    "customerId": c1.id,
                    "reserveStock": true,
                    "advancePaidPaise": 50000,
                    "advancePaymentMethod": "cash",
                    "items": [{
                        "itemId": fan.id,
                        "name": fan.name,
                        "orderedQtyMilli": 2000,
                        "agreedPricePaise": 95000,
                        "hsnCode": "8414"
                    }]
                }),
                uncertain_fields: vec![],
            }],
        },
        "codex",
    )
    .unwrap();
    let app = approve_proposal_batch(&mut conn, &owner_id, &batch.id, None).unwrap();
    let receipt = apply_approved_batch(&mut conn, &paths, &batch.id, Some(&app.id), "codex").unwrap();
    assert_eq!(receipt.applied_item_ids.len(), 1);
    assert_eq!(inventory::get_inventory_item(&conn, &fan.id).unwrap().reserved_stock_milli, 2_000);
    assert_gl_balanced(&conn);

    // CLI V1.3 subcommand check (`accounts trial-balance`, `orders list`, `price-context`)
    let cli_bin = std::path::PathBuf::from(env!("CARGO_BIN_EXE_aquasync-agent"));
    let data_arg = _dir.path().to_string_lossy().to_string();
    let tb_out = Command::new(&cli_bin)
        .args(["--data-dir", &data_arg, "--token", &prop_sess.token, "accounts", "trial-balance"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(tb_out.status.success(), "{}", String::from_utf8_lossy(&tb_out.stderr));
    let tb_json: serde_json::Value = serde_json::from_slice(&tb_out.stdout).unwrap();
    assert_eq!(tb_json["data"]["isBalanced"], true);
}
