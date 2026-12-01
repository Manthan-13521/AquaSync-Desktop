// ============================================================
// tests/v1_4_suite.rs — AquaSync V1.4 Advanced Product Cost Analysis
// & Automatic Purchase / Production Planning Comprehensive Suite
// ============================================================

use aquasync_business_desktop_lib::auth::{
    agent_login, login, require_owner_approval_session, DEFAULT_BOOTSTRAP_ARGON2_HASH,
};
use aquasync_business_desktop_lib::db::{open_connection, run_migrations, seed_defaults, DbPaths};
use aquasync_business_desktop_lib::models::*;
use aquasync_business_desktop_lib::services::{
    accounting, analytics, cost_analysis, customers, engine, exports, inventory, manufacturing,
    orders, planning,
};
use rusqlite::Connection;
use std::process::{Command, Stdio};
use tempfile::TempDir;

fn setup_v1_4_env() -> (TempDir, DbPaths, Connection, String) {
    let dir = TempDir::new().unwrap();
    let paths = DbPaths::from_data_dir(dir.path().to_path_buf()).unwrap();
    let mut conn = open_connection(&paths.db_path).unwrap();
    let ver = run_migrations(&mut conn, &paths.db_path, &paths.backups_dir).unwrap();
    assert_eq!(ver, 8);
    seed_defaults(&conn, DEFAULT_BOOTSTRAP_ARGON2_HASH).unwrap();
    let owner_sess = login(&conn, "business", "6250".into()).unwrap();
    let owner_acc_id = require_owner_approval_session(&conn, &owner_sess.token).unwrap();
    (dir, paths, conn, owner_acc_id)
}

fn assert_gl_balanced(conn: &Connection) {
    assert_eq!(
        accounting::count_unbalanced_journal_entries(conn).unwrap(),
        0,
        "Unbalanced GL journal entry"
    );
    let tb = accounting::get_trial_balance(conn, None).unwrap();
    assert!(tb.is_balanced, "Trial balance mismatch");
    assert_eq!(customers::count_balance_mismatches(conn).unwrap(), 0);
}

fn make_item(
    conn: &mut Connection,
    name: &str,
    sku: &str,
    item_type: &str,
    min_milli: i64,
    sell_paise: i64,
) -> InventoryItemRecord {
    inventory::create_inventory_item_v2(
        conn,
        CreateStockItemV2Input {
            name: name.into(),
            sku: sku.into(),
            category: Some("General".into()),
            unit: "pcs".into(),
            minimum_stock_milli: min_milli,
            item_type: Some(item_type.into()),
            hsn_code: Some("8414".into()),
            default_gst_bps: Some(0),
            default_sell_price_paise: Some(sell_paise),
            opening_stock_milli: None,
            opening_unit_cost_paise: None,
        },
    )
    .unwrap()
}

fn make_party(conn: &mut Connection, name: &str, role: &str) -> CustomerRecord {
    customers::create_party(
        conn,
        CreatePartyInput {
            name: name.into(),
            phone: None,
            business_name: None,
            gst_number: None,
            address: None,
            party_role: Some(role.into()),
        },
    )
    .unwrap()
}

fn buy_stock(
    conn: &mut Connection,
    supplier_id: &str,
    item_id: &str,
    qty_milli: i64,
    unit_cost_paise: i64,
    date: &str,
    idem: &str,
) {
    engine::post_purchase(
        conn,
        CreatePurchaseInput {
            supplier_id: supplier_id.into(),
            items: vec![PurchaseItemInputDto {
                item_id: item_id.into(),
                name: "Material".into(),
                qty_milli,
                unit_cost_paise,
                discount_paise: 0,
                hsn_code: "".into(),
            }],
            inward_freight_paise: 0,
            paid_amount_paise: 0,
            payment_method: None,
            date: Some(date.into()),
            receipt_attachment_id: None,
            idempotency_key: format!("v14_key_{}", idem),
            notes: "".into(),
        },
    )
    .unwrap();
}

#[test]
fn test_v1_4_cost_analysis_variance_bom_revisions_and_profit_simulator() {
    let (_dir, _paths, mut conn, _owner) = setup_v1_4_env();
    let sup = make_party(&mut conn, "Motor Supplier", "SUPPLIER");
    let cust = make_party(&mut conn, "Fan Buyer", "CUSTOMER");

    let motor = make_item(&mut conn, "Motor", "MOT-1", "RAW_MATERIAL", 0, 0);
    let blade = make_item(&mut conn, "Blade Set", "BLD-1", "RAW_MATERIAL", 0, 0);
    let fan = make_item(&mut conn, "Ceiling Fan", "FAN-1", "FINISHED_GOOD", 0, 100_000);

    // Purchase initial batch of raw materials: Motor @ Rs. 400, Blade @ Rs. 150
    buy_stock(&mut conn, &sup.id, &motor.id, 10_000, 40_000, "2026-11-01", "pur-m-1");
    buy_stock(&mut conn, &sup.id, &blade.id, 10_000, 15_000, "2026-11-01", "pur-b-1");

    // Create BOM v1: 1 Motor + 1 Blade + Rs. 50 labour + Rs. 20 overhead = Rs. 620/unit
    let bom = manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Fan Recipe".into(),
            finished_item_id: fan.id.clone(),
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

    // Produce Batch 1: 4 units (should record bom_revision_id for v1)
    let b1 = manufacturing::create_production_batch(
        &mut conn,
        manufacturing::CreateProductionBatchInput {
            bom_id: Some(bom.id.clone()),
            finished_item_id: fan.id.clone(),
            batch_date: Some("2026-11-02".into()),
            planned_qty_milli: 4_000,
            good_qty_milli: Some(4_000),
            wastage_qty_milli: Some(0),
            damaged_qty_milli: Some(0),
            scrap_qty_milli: Some(0),
            scrap_recovery_paise: Some(0),
            labour_cost_paise: Some(20_000),   // 5000/unit
            overhead_cost_paise: Some(8_000),  // 2000/unit
            labour_source: Some("ABSORBED_INTERNAL".into()),
            mode: Some("PRODUCE_NOW".into()),
            consumptions: vec![
                manufacturing::ProductionConsumptionInput {
                    material_item_id: motor.id.clone(),
                    planned_qty_milli: 4_000,
                    actual_qty_milli: 4_000,
                    wastage_qty_milli: Some(0),
                },
                manufacturing::ProductionConsumptionInput {
                    material_item_id: blade.id.clone(),
                    planned_qty_milli: 4_000,
                    actual_qty_milli: 4_000,
                    wastage_qty_milli: Some(0),
                },
            ],
            notes: None,
            idempotency_key: "v14_batch_001".into(),
        },
    )
    .unwrap();
    let rev_id: Option<String> = conn
        .query_row(
            "SELECT bom_revision_id FROM production_batches WHERE id = ?1",
            [&b1.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(rev_id.is_some());

    // Sell 2 units @ Rs. 1,000 before cost rises (historical profit must stay Rs. 380/unit = 760 total)
    engine::post_sale_v2(
        &mut conn,
        PostSaleV2Input {
            customer_id: cust.id.clone(),
            sale_type: "sent".into(),
            items: vec![SaleItemV2Input {
                item_id: Some(fan.id.clone()),
                name: "Ceiling Fan".into(),
                qty_milli: 2_000,
                price_paise: 100_000,
                discount_paise: 0,
                hsn_code: "8414".into(),
            }],
            outward_freight_paise: 0,
            paid_amount_paise: 200_000,
            payment_method: Some("cash".into()),
            date: Some("2026-11-03".into()),
            receipt_attachment_id: None,
            idempotency_key: "sale-fan-1".into(),
            notes: "".into(),
            doc_kind: None,
        },
    )
    .unwrap();

    // Now buy more Motor at higher price (6 pcs @ Rs. 500 => MWA becomes (6*400 + 6*500)/12 = Rs. 450)
    // and Blade at lower price (6 pcs @ Rs. 100 => MWA becomes (6*150 + 6*100)/12 = Rs. 125)
    buy_stock(&mut conn, &sup.id, &motor.id, 6_000, 50_000, "2026-11-05", "pur-m-2");
    buy_stock(&mut conn, &sup.id, &blade.id, 6_000, 10_000, "2026-11-05", "pur-b-2");

    // Edit BOM v2: add 10% scrap on Blade and increase standard labour to Rs. 60
    manufacturing::update_bom(
        &mut conn,
        manufacturing::UpdateBomInput {
            id: bom.id.clone(),
            name: "Fan Recipe v2".into(),
            output_qty_milli: 1_000,
            standard_labour_paise: 6_000,
            standard_overhead_paise: 2_000,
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
                    default_scrap_pct_bps: Some(1_000), // 10% scrap => 1.1 blades/unit
                    notes: None,
                },
            ],
        },
    )
    .unwrap();

    let analysis = cost_analysis::get_product_cost_analysis(&conn, &fan.id, None, None).unwrap();
    assert!(analysis.has_bom);
    assert_eq!(analysis.previous_manufacturing_cost_paise, Some(62_000));
    // Latest est: Motor 450 + Blade 125*1.1 (137.50 -> 13750) + Labour 60 + Overhead 20 = 667.50 (66750 paise)
    assert_eq!(analysis.latest_estimated_cost_paise, 66_750);
    assert_eq!(analysis.cost_change_paise, 4_750);
    assert!(!analysis.cost_drivers.is_empty());
    // Historical profit preserved: 2 * (1000 - 620) = 760 Rs = 76_000 paise
    assert_eq!(analysis.total_sales_revenue_paise, 200_000);
    assert_eq!(analysis.total_accounting_cogs_paise, 124_000);
    assert_eq!(analysis.actual_gross_profit_paise, 76_000);

    // Non-destructive profit simulation must NOT alter DB
    let sim = cost_analysis::simulate_product_profit(cost_analysis::ProfitSimulationInput {
        estimated_unit_cost_paise: analysis.latest_estimated_cost_paise,
        proposed_sell_price_paise: 120_000,
        expected_qty_milli: 10_000,
        desired_margin_bps: Some(5_000),
        desired_profit_paise: None,
    })
    .unwrap();
    assert!(sim.is_estimate);
    assert_eq!(sim.unit_profit_paise, 53_250);
    assert_eq!(sim.required_sell_price_for_margin_paise, Some(133_500));

    // Analytics Product Profitability includes Ceiling Fan
    let adv = analytics::get_advanced_analytics(&conn, "30d").unwrap();
    assert!(adv
        .product_profitability
        .iter()
        .any(|p| p.item_id.as_deref() == Some(fan.id.as_str())));

    // Explicit missing cost handling for uncosted raw material
    let uncosted_mat = make_item(&mut conn, "Capacitor", "CAP-1", "RAW_MATERIAL", 0, 0);
    let uncosted_prod = make_item(&mut conn, "Exhaust Fan", "EXH-1", "FINISHED_GOOD", 0, 50_000);
    manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Exhaust Recipe".into(),
            finished_item_id: uncosted_prod.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(0),
            standard_overhead_paise: Some(0),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: uncosted_mat.id.clone(),
                qty_per_batch_milli: 1_000,
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();
    let miss_analysis =
        cost_analysis::get_product_cost_analysis(&conn, &uncosted_prod.id, None, None).unwrap();
    assert!(miss_analysis.has_missing_costs);
    assert!(miss_analysis
        .missing_cost_components
        .iter()
        .any(|c| c.contains("Capacitor")));

    assert_gl_balanced(&conn);
}

#[test]
fn test_v1_4_cost_analysis_fifo_and_batch_size_weighting() {
    let (_dir, _paths, mut conn, _owner) = setup_v1_4_env();
    conn.execute(
        "UPDATE business_profile SET inventory_valuation_method = 'FIFO' WHERE id = 1",
        [],
    )
    .unwrap();

    let sup = make_party(&mut conn, "Steel Vendor", "SUPPLIER");
    let steel = make_item(&mut conn, "Steel Sheet", "STL-1", "RAW_MATERIAL", 0, 0);
    let tank = make_item(&mut conn, "Water Tank", "TNK-1", "FINISHED_GOOD", 0, 200_000);

    buy_stock(&mut conn, &sup.id, &steel.id, 5_000, 10_000, "2026-11-01", "fifo-p1");
    buy_stock(&mut conn, &sup.id, &steel.id, 5_000, 20_000, "2026-11-02", "fifo-p2");

    let bom = manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Tank BOM".into(),
            finished_item_id: tank.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(0),
            standard_overhead_paise: Some(0),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: steel.id.clone(),
                qty_per_batch_milli: 1_000,
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();

    // Batch 1: 2 units (uses FIFO lot 1 @ Rs. 100)
    manufacturing::create_production_batch(
        &mut conn,
        manufacturing::CreateProductionBatchInput {
            bom_id: Some(bom.id.clone()),
            finished_item_id: tank.id.clone(),
            batch_date: Some("2026-11-03".into()),
            planned_qty_milli: 2_000,
            good_qty_milli: Some(2_000),
            wastage_qty_milli: Some(0),
            damaged_qty_milli: Some(0),
            scrap_qty_milli: Some(0),
            scrap_recovery_paise: Some(0),
            labour_cost_paise: Some(0),
            overhead_cost_paise: Some(0),
            labour_source: Some("ABSORBED_INTERNAL".into()),
            mode: Some("PRODUCE_NOW".into()),
            consumptions: vec![manufacturing::ProductionConsumptionInput {
                material_item_id: steel.id.clone(),
                planned_qty_milli: 2_000,
                actual_qty_milli: 2_000,
                wastage_qty_milli: Some(0),
            }],
            notes: None,
            idempotency_key: "v14_fifo_b1".into(),
        },
    )
    .unwrap();

    // Batch 2: 6 units (3 from lot 1 @ 100 + 3 from lot 2 @ 200 => total 900 / 6 = Rs. 150/unit)
    manufacturing::create_production_batch(
        &mut conn,
        manufacturing::CreateProductionBatchInput {
            bom_id: Some(bom.id.clone()),
            finished_item_id: tank.id.clone(),
            batch_date: Some("2026-11-04".into()),
            planned_qty_milli: 6_000,
            good_qty_milli: Some(6_000),
            wastage_qty_milli: Some(0),
            damaged_qty_milli: Some(0),
            scrap_qty_milli: Some(0),
            scrap_recovery_paise: Some(0),
            labour_cost_paise: Some(0),
            overhead_cost_paise: Some(0),
            labour_source: Some("ABSORBED_INTERNAL".into()),
            mode: Some("PRODUCE_NOW".into()),
            consumptions: vec![manufacturing::ProductionConsumptionInput {
                material_item_id: steel.id.clone(),
                planned_qty_milli: 6_000,
                actual_qty_milli: 6_000,
                wastage_qty_milli: Some(0),
            }],
            notes: None,
            idempotency_key: "v14_fifo_b2".into(),
        },
    )
    .unwrap();

    let analysis = cost_analysis::get_product_cost_analysis(&conn, &tank.id, None, None).unwrap();
    // Weighted avg across 8 units: (2*10000 + 6*15000)/8 = 110000/8 = 13750 paise
    assert_eq!(analysis.weighted_avg_historical_cost_paise, Some(13_750));
    assert_eq!(analysis.latest_actual_manufacturing_cost_paise, Some(15_000));
    // Remaining FIFO lot 2 has 2 units @ Rs. 200 => latest estimated cost uses FIFO next cost = 20_000
    assert_eq!(analysis.latest_estimated_cost_paise, 20_000);
}

#[test]
fn test_v1_4_mrp_shared_materials_orders_wip_incoming_staleness_and_drafts() {
    let (_dir, _paths, mut conn, _owner) = setup_v1_4_env();
    let sup = make_party(&mut conn, "Copper Corp", "SUPPLIER");
    let cust1 = make_party(&mut conn, "Cust 1", "CUSTOMER");
    let cust2 = make_party(&mut conn, "Cust 2", "CUSTOMER");

    // Shared raw material: Copper Wire (min stock = 2, physical = 5)
    let wire = make_item(&mut conn, "Copper Wire", "WIR-1", "RAW_MATERIAL", 2_000, 0);
    buy_stock(&mut conn, &sup.id, &wire.id, 5_000, 30_000, "2026-11-01", "buy-wire");

    // Sub-assembly: Coil (uses 2 Wire per Coil)
    let coil = make_item(&mut conn, "Motor Coil", "COIL-1", "FINISHED_GOOD", 0, 0);
    manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Coil BOM".into(),
            finished_item_id: coil.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(0),
            standard_overhead_paise: Some(0),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: wire.id.clone(),
                qty_per_batch_milli: 2_000,
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();

    // Finished Product A: Pump (uses 1 Coil => 2 Wire per Pump); 1 in stock for partial dispatch
    let pump = make_item(&mut conn, "Water Pump", "PMP-1", "FINISHED_GOOD", 1_000, 150_000);
    buy_stock(&mut conn, &sup.id, &pump.id, 1_000, 100_000, "2026-11-01", "buy-pump-init");
    let pump_bom = manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Pump BOM".into(),
            finished_item_id: pump.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(0),
            standard_overhead_paise: Some(0),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: coil.id.clone(),
                qty_per_batch_milli: 1_000,
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();

    // Finished Product B: Grinder (uses 3 Wire directly)
    let grinder = make_item(&mut conn, "Grinder", "GRD-1", "FINISHED_GOOD", 0, 120_000);
    manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Grinder BOM".into(),
            finished_item_id: grinder.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(0),
            standard_overhead_paise: Some(0),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: wire.id.clone(),
                qty_per_batch_milli: 3_000,
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();

    // Order 1: 4 Pumps
    let ord1 = orders::create_order(
        &mut conn,
        orders::CreateOrderInput {
            customer_id: cust1.id.clone(),
            order_date: Some("2026-11-10".into()),
            expected_delivery_date: Some("2026-11-15".into()),
            advance_paid_paise: Some(0),
            advance_payment_method: None,
            reserve_stock: false,
            notes: None,
            items: vec![orders::OrderItemInput {
                item_id: Some(pump.id.clone()),
                name: pump.name.clone(),
                ordered_qty_milli: 4_000,
                agreed_price_paise: 150_000,
                hsn_code: Some("8414".into()),
            }],
            idempotency_key: "ord-pump-1".into(),
        },
    )
    .unwrap();
    // Partial dispatch of 1 Pump -> remaining pending = 3 Pumps (+ 1 min stock = 4 Pumps)
    orders::dispatch_order(
        &mut conn,
        orders::DispatchOrderInput {
            order_id: ord1.id.clone(),
            dispatch_date: Some("2026-11-11".into()),
            items: vec![orders::DispatchOrderItemInput {
                order_item_id: ord1.items[0].id.clone(),
                dispatch_qty_milli: 1_000,
            }],
            outward_freight_paise: Some(0),
            paid_on_dispatch_paise: Some(0),
            payment_method: None,
            notes: None,
            idempotency_key: "disp-pump-1".into(),
        },
    )
    .unwrap();

    // Order 2: 2 Grinders (=> 6 Wire), plus cancelled order that must be ignored
    orders::create_order(
        &mut conn,
        orders::CreateOrderInput {
            customer_id: cust2.id.clone(),
            order_date: Some("2026-11-10".into()),
            expected_delivery_date: Some("2026-11-16".into()),
            advance_paid_paise: Some(0),
            advance_payment_method: None,
            reserve_stock: false,
            notes: None,
            items: vec![orders::OrderItemInput {
                item_id: Some(grinder.id.clone()),
                name: grinder.name.clone(),
                ordered_qty_milli: 2_000,
                agreed_price_paise: 120_000,
                hsn_code: Some("8414".into()),
            }],
            idempotency_key: "ord-grind-1".into(),
        },
    )
    .unwrap();
    let ord_cancel = orders::create_order(
        &mut conn,
        orders::CreateOrderInput {
            customer_id: cust2.id.clone(),
            order_date: Some("2026-11-10".into()),
            expected_delivery_date: Some("2026-11-16".into()),
            advance_paid_paise: Some(0),
            advance_payment_method: None,
            reserve_stock: false,
            notes: None,
            items: vec![orders::OrderItemInput {
                item_id: Some(grinder.id.clone()),
                name: grinder.name.clone(),
                ordered_qty_milli: 10_000,
                agreed_price_paise: 120_000,
                hsn_code: Some("8414".into()),
            }],
            idempotency_key: "ord-grind-cancel".into(),
        },
    )
    .unwrap();
    orders::cancel_order(
        &mut conn,
        orders::CancelOrderInput {
            order_id: ord_cancel.id.clone(),
            reason: Some("Test cancel".into()),
            refund_advance_method: None,
        },
    )
    .unwrap();

    // Record 1 WIP/Draft Pump batch (reduces Pump net production from 4 to 3 => 6 Wire + 6 Wire = 12 Wire total)
    let draft_batch = planning::create_production_plan_draft(
        &mut conn,
        planning::CreateProductionPlanDraftInput {
            bom_id: pump_bom.id.clone(),
            planned_qty_milli: 1_000,
            batch_date: Some("2026-11-12".into()),
            notes: Some("Draft plan".into()),
            idempotency_key: "draft-pump-1".into(),
        },
    )
    .unwrap();
    assert_eq!(draft_batch.status, "DRAFT");

    // Record auditable incoming supply of 3 Copper Wire
    let inc = planning::create_incoming_supply(
        &mut conn,
        planning::CreateIncomingSupplyInput {
            reference_no: Some("PO-101".into()),
            supplier_id: Some(sup.id.clone()),
            item_id: wire.id.clone(),
            ordered_qty_milli: 3_000,
            expected_unit_cost_paise: Some(30_000),
            expected_date: Some("2026-11-14".into()),
            lead_time_days: Some(3),
            notes: None,
            idempotency_key: "inc-wire-1".into(),
        },
    )
    .unwrap();
    assert_eq!(inc.status, "CONFIRMED");

    let plan = planning::generate_purchase_and_production_plan(
        &conn,
        &planning::GeneratePlanInput {
            customer_id: None,
            product_id: None,
            include_min_stock: Some(true),
            additional_production: vec![],
        },
    )
    .unwrap();

    // Wire needed: 6 (Pump) + 6 (Grinder) = 12. Physical = 5, Incoming = 3, Min Stock = 2 => Shortage = 6 Wire!
    let wire_row = plan
        .purchase_suggestions
        .iter()
        .find(|s| s.item_id == wire.id)
        .expect("Wire suggestion missing");
    assert_eq!(wire_row.required_qty_milli, 12_000);
    assert_eq!(wire_row.available_stock_milli, 5_000);
    assert_eq!(wire_row.incoming_qty_milli, 3_000);
    assert_eq!(wire_row.suggested_purchase_qty_milli, 6_000);

    // Purchase Draft creation, idempotency, duplicate prevention & cancellation
    let draft = planning::create_purchase_draft_from_plan(
        &mut conn,
        planning::CreatePurchaseDraftInput {
            supplier_id: Some(sup.id.clone()),
            plan_fingerprint: Some(plan.state_fingerprint.clone()),
            notes: None,
            items: vec![planning::PurchaseDraftItemInput {
                item_id: wire.id.clone(),
                suggested_qty_milli: wire_row.suggested_purchase_qty_milli,
                estimated_unit_cost_paise: Some(wire_row.latest_purchase_price_paise),
                reason: Some(wire_row.reason.clone()),
                required_date: Some(wire_row.required_date.clone()),
            }],
            idempotency_key: "v14_pdraft_001".into(),
        },
    )
    .unwrap();
    let draft_idem = planning::create_purchase_draft_from_plan(
        &mut conn,
        planning::CreatePurchaseDraftInput {
            supplier_id: Some(sup.id.clone()),
            plan_fingerprint: Some(plan.state_fingerprint.clone()),
            notes: None,
            items: vec![planning::PurchaseDraftItemInput {
                item_id: wire.id.clone(),
                suggested_qty_milli: wire_row.suggested_purchase_qty_milli,
                estimated_unit_cost_paise: Some(wire_row.latest_purchase_price_paise),
                reason: Some(wire_row.reason.clone()),
                required_date: Some(wire_row.required_date.clone()),
            }],
            idempotency_key: "v14_pdraft_001".into(),
        },
    )
    .unwrap();
    assert_eq!(draft.id, draft_idem.id);
    let dup_err = planning::create_purchase_draft_from_plan(
        &mut conn,
        planning::CreatePurchaseDraftInput {
            supplier_id: Some(sup.id.clone()),
            plan_fingerprint: Some(plan.state_fingerprint.clone()),
            notes: None,
            items: vec![planning::PurchaseDraftItemInput {
                item_id: wire.id.clone(),
                suggested_qty_milli: wire_row.suggested_purchase_qty_milli,
                estimated_unit_cost_paise: Some(wire_row.latest_purchase_price_paise),
                reason: Some(wire_row.reason.clone()),
                required_date: Some(wire_row.required_date.clone()),
            }],
            idempotency_key: "v14_pdraft_002".into(),
        },
    );
    assert!(dup_err.is_err());

    // Plan staleness check: currently fresh, then becomes stale when incoming supply is cancelled
    let fresh = planning::check_plan_staleness(&conn, &plan.state_fingerprint).unwrap();
    assert!(!fresh.is_stale);

    planning::update_incoming_supply_status(&mut conn, &inc.id, "CANCELLED", None).unwrap();
    let stale = planning::check_plan_staleness(&conn, &plan.state_fingerprint).unwrap();
    assert!(stale.is_stale);

    // XLSX & PDF exports succeed with non-empty bytes
    let xlsx = exports::export_purchase_plan_xlsx(&plan).unwrap();
    assert!(!xlsx.data_b64.is_empty());
    let pdf = exports::export_purchase_plan_pdf(&plan).unwrap();
    assert!(!pdf.data_b64.is_empty());

    // Drafts & simulations caused zero stock or GL mutation
    let wire_after = inventory::get_inventory_item(&conn, &wire.id).unwrap();
    assert_eq!(wire_after.current_stock_milli, 5_000);
    assert_gl_balanced(&conn);
}

#[test]
fn test_v1_4_cli_read_only_cost_and_planning_commands() {
    let (dir, _paths, mut conn, _owner) = setup_v1_4_env();
    let sup = make_party(&mut conn, "CLI Supplier", "SUPPLIER");
    let raw = make_item(&mut conn, "CLI Raw", "CLIR-1", "RAW_MATERIAL", 2_000, 0);
    buy_stock(&mut conn, &sup.id, &raw.id, 1_000, 10_000, "2026-11-01", "cli-p1");

    let agent_sess = agent_login(&conn, "business", "6250".into(), "read", "codex").unwrap();
    let bin_path = env!("CARGO_BIN_EXE_aquasync-agent");

    let run_cli = |args: &[&str]| -> serde_json::Value {
        let out = Command::new(bin_path)
            .arg("--data-dir")
            .arg(dir.path())
            .arg("--token")
            .arg(&agent_sess.token)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "CLI failed {:?}: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };

    let ca = run_cli(&["cost-analysis", "--item-id", &raw.id]);
    assert_eq!(ca["ok"], true);
    assert_eq!(ca["schemaVersion"], 8);
    assert_eq!(ca["data"]["itemId"], raw.id);

    let plan = run_cli(&["planning", "generate"]);
    assert_eq!(plan["ok"], true);
    assert_eq!(plan["data"]["purchaseSuggestions"][0]["itemId"], raw.id);

    let inc = run_cli(&["planning", "incoming", "list"]);
    assert_eq!(inc["ok"], true);

    let drafts = run_cli(&["planning", "drafts", "list"]);
    assert_eq!(drafts["ok"], true);

    let plan_no_min = run_cli(&["planning", "generate", "--no-min-stock"]);
    assert_eq!(plan_no_min["ok"], true);
    assert_eq!(plan_no_min["data"]["includeMinStock"], false);
    assert!(plan_no_min["data"]["purchaseSuggestions"].as_array().unwrap().is_empty());

    let ca_dated = run_cli(&["cost-analysis", "--item-id", &raw.id, "--start", "2026-11-01", "--end", "2026-11-02"]);
    assert_eq!(ca_dated["ok"], true);
}

#[test]
fn test_v1_4_audit_fixes_fifo_uncosted_returns_subassembly_pool_and_batch_reversal() {
    let (_dir, _paths, mut conn, _owner) = setup_v1_4_env();
    let sup = make_party(&mut conn, "Audit Supplier", "SUPPLIER");
    let cust = make_party(&mut conn, "Audit Buyer", "CUSTOMER");

    // 1. FIFO oldest remaining lot test (Lot 1 has 2 left @ 100, Lot 2 has 5 @ 200 -> est must be 100!)
    conn.execute("UPDATE business_profile SET inventory_valuation_method = 'FIFO' WHERE id = 1", []).unwrap();
    let steel = make_item(&mut conn, "FIFO Plate", "FPL-1", "RAW_MATERIAL", 0, 0);
    buy_stock(&mut conn, &sup.id, &steel.id, 4_000, 10_000, "2026-11-01", "fp-buy-1");
    buy_stock(&mut conn, &sup.id, &steel.id, 5_000, 20_000, "2026-11-02", "fp-buy-2");
    let plate_prod = make_item(&mut conn, "FIFO Vessel", "FVS-1", "FINISHED_GOOD", 0, 50_000);
    let vessel_bom = manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Vessel BOM".into(),
            finished_item_id: plate_prod.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(0),
            standard_overhead_paise: Some(0),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: steel.id.clone(),
                qty_per_batch_milli: 1_000,
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();
    // WIP started on Nov 02 consuming 2 Lot 1 -> leaves 2 in Lot 1 (@100) + 5 in Lot 2 (@200)
    let wip = manufacturing::create_production_batch(
        &mut conn,
        manufacturing::CreateProductionBatchInput {
            bom_id: Some(vessel_bom.id.clone()),
            finished_item_id: plate_prod.id.clone(),
            batch_date: Some("2026-11-02".into()),
            planned_qty_milli: 2_000,
            good_qty_milli: None,
            wastage_qty_milli: None,
            damaged_qty_milli: None,
            scrap_qty_milli: None,
            scrap_recovery_paise: None,
            labour_cost_paise: Some(0),
            overhead_cost_paise: Some(0),
            labour_source: Some("ABSORBED_INTERNAL".into()),
            mode: Some("START_WIP".into()),
            consumptions: vec![manufacturing::ProductionConsumptionInput {
                material_item_id: steel.id.clone(),
                planned_qty_milli: 2_000,
                actual_qty_milli: 1_500,
                wastage_qty_milli: Some(500),
            }],
            notes: None,
            idempotency_key: "v14_wip_late_comp".into(),
        },
    )
    .unwrap();
    // Complete WIP later on Nov 10 -> then reverse it! Previously failed chronology check!
    manufacturing::complete_production_batch(
        &mut conn,
        manufacturing::CompleteProductionBatchInput {
            batch_id: wip.id.clone(),
            completion_date: Some("2026-11-10".into()),
            good_qty_milli: 2_000,
            wastage_qty_milli: Some(0),
            damaged_qty_milli: Some(0),
            scrap_qty_milli: Some(0),
            scrap_recovery_paise: Some(0),
            labour_cost_paise: Some(0),
            overhead_cost_paise: Some(0),
            labour_source: Some("ABSORBED_INTERNAL".into()),
            notes: None,
        },
    )
    .unwrap();
    let ca_fifo = cost_analysis::get_product_cost_analysis(&conn, &plate_prod.id, None, None).unwrap();
    assert_eq!(ca_fifo.latest_estimated_cost_paise, 10_000); // Oldest remaining lot 1!
    manufacturing::reverse_production_batch(&mut conn, &wip.id, "Audit reversal chronology test").unwrap();

    // 2. Uncosted sale (negative stock temporarily allowed) must NOT inflate gross profit to 100%, and returns must reduce GP!
    conn.execute("UPDATE business_profile SET allow_negative_stock = 1 WHERE id = 1", []).unwrap();
    let uncosted_item = make_item(&mut conn, "Uncosted Pipe", "UPP-1", "TRADED_GOOD", 0, 50_000);
    engine::post_sale_v2(
        &mut conn,
        PostSaleV2Input {
            customer_id: cust.id.clone(),
            sale_type: "sent".into(),
            items: vec![SaleItemV2Input {
                item_id: Some(uncosted_item.id.clone()),
                name: "Uncosted Pipe".into(),
                qty_milli: 2_000,
                price_paise: 50_000,
                discount_paise: 0,
                hsn_code: "8414".into(),
            }],
            outward_freight_paise: 0,
            paid_amount_paise: 0,
            payment_method: None,
            date: Some("2026-11-05".into()),
            receipt_attachment_id: None,
            idempotency_key: "v14_uncosted_s1".into(),
            notes: "".into(),
            doc_kind: None,
        },
    )
    .unwrap();
    let ca_uncosted = cost_analysis::get_product_cost_analysis(&conn, &uncosted_item.id, None, None).unwrap();
    assert_eq!(ca_uncosted.total_sales_revenue_paise, 100_000);
    assert_eq!(ca_uncosted.uncosted_sales_lines, 1);
    assert_eq!(ca_uncosted.actual_gross_profit_paise, 0); // Never 100% fake profit!

    conn.execute("UPDATE business_profile SET allow_negative_stock = 0 WHERE id = 1", []).unwrap();

    // 3. Shared sub-assembly pool + traded good reservation non-double-subtraction
    let wire = make_item(&mut conn, "Pool Wire", "PWIR-1", "RAW_MATERIAL", 0, 0);
    let coil = make_item(&mut conn, "Pool Coil", "PCOIL-1", "FINISHED_GOOD", 0, 0);
    buy_stock(&mut conn, &sup.id, &coil.id, 5_000, 10_000, "2026-11-01", "pool-coil-buy"); // 5 Coils available
    manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Pool Coil BOM".into(),
            finished_item_id: coil.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(0),
            standard_overhead_paise: Some(0),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: wire.id.clone(),
                qty_per_batch_milli: 2_000, // 2 Wire per Coil
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();
    let prod_a = make_item(&mut conn, "Pool Motor A", "PMTA-1", "FINISHED_GOOD", 0, 100_000);
    let prod_b = make_item(&mut conn, "Pool Motor B", "PMTB-1", "FINISHED_GOOD", 0, 100_000);
    for (p, nm) in [(&prod_a, "Motor A BOM"), (&prod_b, "Motor B BOM")] {
        manufacturing::create_bom(
            &mut conn,
            manufacturing::CreateBomInput {
                name: nm.into(),
                finished_item_id: p.id.clone(),
                output_qty_milli: 1_000,
                standard_labour_paise: Some(0),
                standard_overhead_paise: Some(0),
                notes: None,
                items: vec![manufacturing::BomItemInput {
                    material_item_id: coil.id.clone(),
                    qty_per_batch_milli: 1_000,
                    default_scrap_pct_bps: Some(0),
                    notes: None,
                }],
            },
        )
        .unwrap();
    }
    // Single multi-item order: 4 Motor A + 4 Motor B + 12 Traded Switch (10 Switch physical, 8 reserved)
    let sw = make_item(&mut conn, "Pool Switch", "PSW-1", "TRADED_GOOD", 0, 10_000);
    buy_stock(&mut conn, &sup.id, &sw.id, 10_000, 5_000, "2026-11-01", "pool-sw-buy");
    // Order 1 reserves 8 switches (leaving 2 unreserved out of 10 physical)
    orders::create_order(
        &mut conn,
        orders::CreateOrderInput {
            customer_id: cust.id.clone(),
            order_date: Some("2026-11-12".into()),
            expected_delivery_date: Some("2026-11-18".into()),
            advance_paid_paise: Some(0),
            advance_payment_method: None,
            reserve_stock: true,
            notes: None,
            items: vec![orders::OrderItemInput {
                item_id: Some(sw.id.clone()),
                name: sw.name.clone(),
                ordered_qty_milli: 8_000,
                agreed_price_paise: 10_000,
                hsn_code: Some("8414".into()),
            }],
            idempotency_key: "v14_multi_ord_1".into(),
        },
    )
    .unwrap();
    // Order 2 demands 4 Motor A + 4 Motor B + 4 Switches -> total switches = 12, physical = 10, reserved_for_open = 8 -> buy ONLY 2!
    orders::create_order(
        &mut conn,
        orders::CreateOrderInput {
            customer_id: cust.id.clone(),
            order_date: Some("2026-11-12".into()),
            expected_delivery_date: Some("2026-11-18".into()),
            advance_paid_paise: Some(0),
            advance_payment_method: None,
            reserve_stock: false,
            notes: None,
            items: vec![
                orders::OrderItemInput {
                    item_id: Some(prod_a.id.clone()),
                    name: prod_a.name.clone(),
                    ordered_qty_milli: 4_000,
                    agreed_price_paise: 100_000,
                    hsn_code: Some("8414".into()),
                },
                orders::OrderItemInput {
                    item_id: Some(prod_b.id.clone()),
                    name: prod_b.name.clone(),
                    ordered_qty_milli: 4_000,
                    agreed_price_paise: 100_000,
                    hsn_code: Some("8414".into()),
                },
                orders::OrderItemInput {
                    item_id: Some(sw.id.clone()),
                    name: sw.name.clone(),
                    ordered_qty_milli: 4_000,
                    agreed_price_paise: 10_000,
                    hsn_code: Some("8414".into()),
                },
            ],
            idempotency_key: "v14_multi_ord_2".into(),
        },
    )
    .unwrap();

    let pl = planning::generate_purchase_and_production_plan(
        &conn,
        &planning::GeneratePlanInput {
            customer_id: None,
            product_id: None,
            include_min_stock: Some(false),
            additional_production: vec![],
        },
    )
    .unwrap();
    assert_eq!(pl.total_pending_orders_count, 2); // Distinct order count = 2, not 4!
    let wire_sug = pl.purchase_suggestions.iter().find(|s| s.item_id == wire.id).expect("Pool Wire must be suggested");
    assert_eq!(wire_sug.suggested_purchase_qty_milli, 6_000); // 8 Coils needed - 5 available = 3 Coils => 6 Wire!
    let sw_sug = pl.purchase_suggestions.iter().find(|s| s.item_id == sw.id).expect("Switch suggestion");
    assert_eq!(sw_sug.suggested_purchase_qty_milli, 2_000); // 12 - 10 = 2 (no reservation double-subtraction!)

    // Empty fingerprint is always stale & draft rejects it inside transaction
    assert!(planning::check_plan_staleness(&conn, "").unwrap().is_stale);
    assert!(planning::create_purchase_draft_from_plan(
        &mut conn,
        planning::CreatePurchaseDraftInput {
            supplier_id: None,
            plan_fingerprint: None,
            notes: None,
            items: vec![planning::PurchaseDraftItemInput {
                item_id: wire.id.clone(),
                suggested_qty_milli: 1_000,
                estimated_unit_cost_paise: Some(1_000),
                reason: None,
                required_date: None,
            }],
            idempotency_key: "v14_empty_fp_draft".into(),
        }
    ).is_err());

    assert_gl_balanced(&conn);
}

#[test]
#[ignore]
fn bench_v1_4_scale_normal_100k_and_3m() {
    use std::time::Instant;
    let base_dir = std::path::PathBuf::from("/tmp/aquasync_bench_v14");
    let _ = std::fs::remove_dir_all(&base_dir);
    std::fs::create_dir_all(&base_dir).unwrap();

    let paths = DbPaths::from_data_dir(base_dir.clone()).unwrap();
    let mut conn = open_connection(&paths.db_path).unwrap();
    run_migrations(&mut conn, &paths.db_path, &paths.backups_dir).unwrap();
    seed_defaults(&conn, DEFAULT_BOOTSTRAP_ARGON2_HASH).unwrap();

    let sup = make_party(&mut conn, "Bench Supplier", "SUPPLIER");
    let cust = make_party(&mut conn, "Bench Customer", "CUSTOMER");
    let motor = make_item(&mut conn, "Bench Motor", "BMOT-1", "RAW_MATERIAL", 5_000, 0);
    let fan = make_item(&mut conn, "Bench Fan", "BFAN-1", "FINISHED_GOOD", 2_000, 120_000);
    buy_stock(&mut conn, &sup.id, &motor.id, 1_000_000, 40_000, "2026-11-01", "bench-pur-init");
    let bom = manufacturing::create_bom(
        &mut conn,
        manufacturing::CreateBomInput {
            name: "Bench Fan BOM".into(),
            finished_item_id: fan.id.clone(),
            output_qty_milli: 1_000,
            standard_labour_paise: Some(5_000),
            standard_overhead_paise: Some(2_000),
            notes: None,
            items: vec![manufacturing::BomItemInput {
                material_item_id: motor.id.clone(),
                qty_per_batch_milli: 1_000,
                default_scrap_pct_bps: Some(0),
                notes: None,
            }],
        },
    )
    .unwrap();
    orders::create_order(
        &mut conn,
        orders::CreateOrderInput {
            customer_id: cust.id.clone(),
            order_date: Some("2026-11-10".into()),
            expected_delivery_date: Some("2026-11-20".into()),
            advance_paid_paise: Some(0),
            advance_payment_method: None,
            reserve_stock: false,
            notes: None,
            items: vec![orders::OrderItemInput {
                item_id: Some(fan.id.clone()),
                name: fan.name.clone(),
                ordered_qty_milli: 10_000,
                agreed_price_paise: 120_000,
                hsn_code: Some("8414".into()),
            }],
            idempotency_key: "bench-ord-init".into(),
        },
    )
    .unwrap();

    let measure = |label: &str, conn: &Connection| {
        let t0 = Instant::now();
        let ca = cost_analysis::get_product_cost_analysis(conn, &fan.id, None, None).unwrap();
        let ca_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        let pl = planning::generate_purchase_and_production_plan(
            conn,
            &planning::GeneratePlanInput {
                customer_id: None,
                product_id: None,
                include_min_stock: Some(true),
                additional_production: vec![],
            },
        )
        .unwrap();
        let pl_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let db_mb = std::fs::metadata(&paths.db_path).map(|m| m.len() as f64 / (1024.0 * 1024.0)).unwrap_or(0.0);
        println!(
            "[BENCH {label}] cost_analysis={ca_ms:.2}ms (drivers={}), planning={pl_ms:.2}ms (reqs={}, sugs={}), db={db_mb:.2}MB",
            ca.cost_drivers.len(),
            pl.production_requirements.len(),
            pl.purchase_suggestions.len()
        );
    };

    measure("NORMAL", &conn);

    // Seed up to 100K inventory_transactions + transactions
    let seed_rows = |conn: &mut Connection, start: usize, end: usize| {
        let tx = conn.transaction().unwrap();
        {
            let mut stmt = tx
                .prepare_cached(
                    "INSERT INTO inventory_transactions (id, txn_code, item_id, action, reason, quantity_milli, previous_stock_milli, new_stock_milli, unit_cost_paise, value_delta_paise, stock_value_after_paise, tx_date, created_at, created_at_epoch_ms, notes)
                     VALUES (?1, ?2, ?3, 'STOCK_IN', 'PURCHASE', 1000, 1000000, 1001000, 40000, 40000, 40000000, '2026-11-01', '2026-11-01T10:00:00Z', ?4, 'bench')",
                )
                .unwrap();
            for i in start..end {
                let id = format!("btx-{}", i);
                let code = format!("BTX-{}", i);
                let ts = 1762000000000_i64 + i as i64;
                stmt.execute(rusqlite::params![id, code, motor.id, ts]).unwrap();
            }
        }
        tx.commit().unwrap();
    };

    seed_rows(&mut conn, 0, 100_000);
    measure("100K_ROWS", &conn);

    seed_rows(&mut conn, 100_000, 3_325_000);
    measure("3.325M_ROWS", &conn);

    let _ = bom;
    drop(conn);
    let _ = std::fs::remove_dir_all(&base_dir);
}

#[test]
fn v14_wal_truncate_reclaims_wal_and_txn_code_uses_full_uuid() {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base_dir = std::env::temp_dir().join(format!("aquasync_v14_wal_test_{ts}"));
    let _ = std::fs::remove_dir_all(&base_dir);
    let st = aquasync_business_desktop_lib::state::AppState::initialize(base_dir.clone()).unwrap();

    st.with_conn(|conn| {
        let item = inventory::create_inventory_item_v2(
            conn,
            CreateStockItemV2Input {
                name: "WAL Test Motor".into(),
                sku: "WAL-MOT-1".into(),
                category: Some("Parts".into()),
                unit: "pcs".into(),
                minimum_stock_milli: 1000,
                item_type: Some("RAW_MATERIAL".into()),
                hsn_code: None,
                default_gst_bps: Some(0),
                default_sell_price_paise: Some(0),
                opening_stock_milli: Some(10_000),
                opening_unit_cost_paise: Some(50_000),
            },
        )?;
        let mv: String = conn.query_row(
            "SELECT txn_code FROM inventory_transactions WHERE item_id = ?1 LIMIT 1",
            rusqlite::params![item.id],
            |r| r.get(0),
        )?;
        assert!(
            mv.starts_with("IN-") && mv.len() == 35,
            "Expected full 32-hex UUID txn_code IN-<32>, got {mv}"
        );
        Ok(())
    })
    .unwrap();

    let wal_path = st.paths.db_dir.join("aquasync.db-wal");
    let before_wal = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
    assert!(before_wal > 0, "Expected non-empty WAL prior to truncate");

    st.checkpoint_wal_truncate();
    let after_wal = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
    assert_eq!(after_wal, 0, "Expected WAL to reclaim to 0 bytes after TRUNCATE checkpoint");

    drop(st);
    let _ = std::fs::remove_dir_all(&base_dir);
}
