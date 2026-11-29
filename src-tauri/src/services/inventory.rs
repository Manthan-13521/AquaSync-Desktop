//! Inventory & Stock service — CRUD, IN/OUT movements, optimistic concurrency, audit log.
//!
//! Quantities are stored as integer `i64` milli-units (`1000` = `1.000` unit).

use crate::error::{AppError, AppResult};
use crate::models::{
    CreateStockItemInput, InventoryItemRecord, InventoryKpis, InventoryMovementRecord,
    InventoryPageResponse, PaginatedResponse, StockMovementInput, UpdateStockItemInput,
};
use crate::services::ist_today_range_ms;
use chrono::Utc;
use rusqlite::{params, types::Value as SqlValue, Connection, OptionalExtension};

const VALID_REASONS: &[&str] = &[
    "OPENING_STOCK",
    "PURCHASE",
    "SALE",
    "CONSUMPTION",
    "DAMAGE",
    "WASTAGE",
    "RETURN",
    "ADJUSTMENT",
];

fn validate_reason(reason: &str) -> AppResult<String> {
    let norm = reason.trim().to_uppercase();
    if VALID_REASONS.contains(&norm.as_str()) {
        Ok(norm)
    } else {
        Err(AppError::Validation(format!(
            "Invalid stock reason '{}'. Expected one of: {}",
            reason,
            VALID_REASONS.join(", ")
        )))
    }
}

pub fn get_inventory_item(conn: &Connection, id: &str) -> AppResult<InventoryItemRecord> {
    conn.query_row(
        "SELECT id, name, sku, category, unit, current_stock_milli, minimum_stock_milli, version, updated_at
         FROM inventory_items WHERE id = ?1 AND is_archived = 0",
        [id],
        |r| {
            Ok(InventoryItemRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                sku: r.get(2)?,
                category: r.get(3)?,
                unit: r.get(4)?,
                current_stock_milli: r.get(5)?,
                minimum_stock_milli: r.get(6)?,
                version: r.get(7)?,
                updated_at: r.get(8)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("Inventory item not found".into()))
}

pub fn get_inventory_page(
    conn: &Connection,
    search: Option<&str>,
    page: Option<i64>,
    limit: Option<i64>,
) -> AppResult<InventoryPageResponse> {
    let page = page.unwrap_or(1).max(1);
    let limit = limit.unwrap_or(50).clamp(1, 200);
    let offset = (page - 1) * limit;

    let mut clauses = vec!["is_archived = 0".to_string()];
    let mut bind_vals: Vec<SqlValue> = Vec::new();
    if let Some(s) = search.map(str::trim).filter(|s| !s.is_empty()) {
        let pat = format!("%{}%", s.to_lowercase());
        let p1 = bind_vals.len() + 1;
        let p2 = bind_vals.len() + 2;
        let p3 = bind_vals.len() + 3;
        clauses.push(format!(
            "(name_lower LIKE ?{p1} OR LOWER(sku) LIKE ?{p2} OR category_lower LIKE ?{p3})"
        ));
        bind_vals.push(SqlValue::Text(pat.clone()));
        bind_vals.push(SqlValue::Text(pat.clone()));
        bind_vals.push(SqlValue::Text(pat));
    }

    let where_sql = format!("WHERE {}", clauses.join(" AND "));
    let count_sql = format!("SELECT COUNT(*) FROM inventory_items {where_sql}");
    let total: i64 = conn.query_row(
        &count_sql,
        rusqlite::params_from_iter(bind_vals.iter()),
        |r| r.get(0),
    )?;

    let mut page_params = bind_vals;
    let lim_idx = page_params.len() + 1;
    let off_idx = page_params.len() + 2;
    page_params.push(SqlValue::Integer(limit));
    page_params.push(SqlValue::Integer(offset));

    let sql = format!(
        "SELECT id, name, sku, category, unit, current_stock_milli, minimum_stock_milli, version, updated_at
         FROM inventory_items
         {where_sql}
         ORDER BY updated_at DESC, name_lower ASC
         LIMIT ?{lim_idx} OFFSET ?{off_idx}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map(rusqlite::params_from_iter(page_params.iter()), |r| {
            Ok(InventoryItemRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                sku: r.get(2)?,
                category: r.get(3)?,
                unit: r.get(4)?,
                current_stock_milli: r.get(5)?,
                minimum_stock_milli: r.get(6)?,
                version: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let (total_products, healthy, near_minimum, low_stock, out_of_stock): (i64, i64, i64, i64, i64) =
        conn.query_row(
            "SELECT
                COUNT(*),
                COALESCE(SUM(CASE WHEN current_stock_milli > 0 AND current_stock_milli >= (minimum_stock_milli * 125 / 100) THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN current_stock_milli > 0 AND current_stock_milli >= minimum_stock_milli AND current_stock_milli < (minimum_stock_milli * 125 / 100) THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN current_stock_milli > 0 AND current_stock_milli < minimum_stock_milli THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN current_stock_milli <= 0 THEN 1 ELSE 0 END), 0)
             FROM inventory_items WHERE is_archived = 0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;

    let (day_start, now_ms) = ist_today_range_ms(Utc::now());
    let todays_consumption_milli: i64 = conn.query_row(
        "SELECT COALESCE(SUM(quantity_milli), 0)
         FROM inventory_transactions
         WHERE action = 'STOCK_OUT' AND created_at_epoch_ms BETWEEN ?1 AND ?2",
        params![day_start, now_ms],
        |r| r.get(0),
    )?;

    let total_pages = if total == 0 {
        1
    } else {
        (total + limit - 1) / limit
    };

    Ok(InventoryPageResponse {
        items,
        kpis: InventoryKpis {
            total_products,
            healthy,
            near_minimum,
            low_stock,
            out_of_stock,
            todays_consumption_milli,
        },
        total,
        page,
        limit,
        total_pages,
    })
}

pub fn create_inventory_item(
    conn: &mut Connection,
    input: CreateStockItemInput,
) -> AppResult<InventoryItemRecord> {
    let tx = conn.transaction()?;
    let item = create_inventory_item_in_tx(&tx, input)?;
    tx.commit()?;
    Ok(item)
}

pub fn create_inventory_item_in_tx(
    conn: &Connection,
    input: CreateStockItemInput,
) -> AppResult<InventoryItemRecord> {
    let name = input.name.trim().to_string();
    let sku = input.sku.trim().to_uppercase();
    let unit = input.unit.trim().to_string();
    if name.is_empty() || name.len() > 150 {
        return Err(AppError::Validation("Product name must be 1-150 chars".into()));
    }
    if sku.is_empty() || sku.len() > 60 {
        return Err(AppError::Validation("SKU must be 1-60 chars".into()));
    }
    if unit.is_empty() || unit.len() > 30 {
        return Err(AppError::Validation("Unit must be 1-30 chars".into()));
    }
    if input.minimum_stock_milli < 0 {
        return Err(AppError::Validation(
            "Minimum stock threshold cannot be negative".into(),
        ));
    }
    let category = input
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("General")
        .to_string();

    let id = uuid::Uuid::new_v4().to_string();
    let now_str = Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO inventory_items (
            id, name, name_lower, sku, category, category_lower, unit,
            current_stock_milli, minimum_stock_milli, version, is_archived, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, 1, 0, ?9, ?9)",
        params![
            id,
            name,
            name.to_lowercase(),
            sku,
            category,
            category.to_lowercase(),
            unit,
            input.minimum_stock_milli,
            now_str
        ],
    )?;
    conn.execute(
        "INSERT INTO audit_log (action, entity_type, entity_id, details_json, created_at)
         VALUES ('STOCK_ITEM_CREATED', 'inventory_items', ?1, ?2, ?3)",
        params![
            id,
            serde_json::json!({ "name": name, "sku": sku }).to_string(),
            now_str
        ],
    )?;

    get_inventory_item(conn, &id)
}

pub fn update_inventory_item(
    conn: &Connection,
    input: UpdateStockItemInput,
) -> AppResult<InventoryItemRecord> {
    let existing = get_inventory_item(conn, &input.id)?;
    let name = input
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.name);
    let category = input
        .category
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.category);
    let unit = input
        .unit
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.unit);
    let min_stock = input
        .minimum_stock_milli
        .unwrap_or(existing.minimum_stock_milli);
    if min_stock < 0 {
        return Err(AppError::Validation(
            "Minimum stock threshold cannot be negative".into(),
        ));
    }
    let now_str = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE inventory_items
         SET name = ?1, name_lower = ?2, category = ?3, category_lower = ?4,
             unit = ?5, minimum_stock_milli = ?6, updated_at = ?7
         WHERE id = ?8 AND is_archived = 0",
        params![
            name,
            name.to_lowercase(),
            category,
            category.to_lowercase(),
            unit,
            min_stock,
            now_str,
            input.id
        ],
    )?;
    get_inventory_item(conn, &input.id)
}

fn apply_stock_movement(
    conn: &mut Connection,
    input: StockMovementInput,
    is_in: bool,
) -> AppResult<InventoryItemRecord> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let item = apply_stock_movement_in_tx(&tx, input, is_in)?;
    tx.commit()?;
    Ok(item)
}

pub fn apply_stock_movement_in_tx(
    conn: &Connection,
    input: StockMovementInput,
    is_in: bool,
) -> AppResult<InventoryItemRecord> {
    if input.quantity_milli <= 0 {
        return Err(AppError::Validation(
            "Movement quantity must be greater than 0".into(),
        ));
    }
    let reason = validate_reason(&input.reason)?;
    let notes = input
        .notes
        .unwrap_or_default()
        .trim()
        .chars()
        .take(500)
        .collect::<String>();

    let row: Option<(i64, i64)> = conn
        .query_row(
            "SELECT current_stock_milli, version FROM inventory_items WHERE id = ?1 AND is_archived = 0",
            [&input.item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((prev_stock, cur_version)) = row else {
        return Err(AppError::NotFound("Inventory item not found".into()));
    };

    if let Some(expected) = input.expected_version {
        if expected != cur_version {
            return Err(AppError::Conflict(format!(
                "Stock version mismatch (expected {}, current {}). Please refresh and retry.",
                expected, cur_version
            )));
        }
    }

    let new_stock = if is_in {
        prev_stock
            .checked_add(input.quantity_milli)
            .ok_or_else(|| AppError::Validation("Stock quantity overflow".into()))?
    } else {
        if prev_stock < input.quantity_milli {
            return Err(AppError::InsufficientStock(format!(
                "Available stock ({:.3}) is less than requested ({:.3})",
                prev_stock as f64 / 1000.0,
                input.quantity_milli as f64 / 1000.0
            )));
        }
        prev_stock - input.quantity_milli
    };

    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let now_ms = now.timestamp_millis();

    let updated = conn.execute(
        "UPDATE inventory_items
         SET current_stock_milli = ?1, version = version + 1, updated_at = ?2
         WHERE id = ?3 AND version = ?4 AND is_archived = 0",
        params![new_stock, now_str, input.item_id, cur_version],
    )?;
    if updated == 0 {
        return Err(AppError::Conflict(
            "Concurrent stock modification detected; please retry.".into(),
        ));
    }

    let mv_id = uuid::Uuid::new_v4().to_string();
    let txn_code = format!(
        "{}-{}",
        if is_in { "IN" } else { "OUT" },
        &mv_id[..8].to_uppercase()
    );
    let action = if is_in { "STOCK_IN" } else { "STOCK_OUT" };

    conn.execute(
        "INSERT INTO inventory_transactions (
            id, txn_code, item_id, action, reason, quantity_milli,
            previous_stock_milli, new_stock_milli, notes, created_at, created_at_epoch_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            mv_id,
            txn_code,
            input.item_id,
            action,
            reason,
            input.quantity_milli,
            prev_stock,
            new_stock,
            notes,
            now_str,
            now_ms
        ],
    )?;

    get_inventory_item(conn, &input.item_id)
}

pub fn stock_in(conn: &mut Connection, input: StockMovementInput) -> AppResult<InventoryItemRecord> {
    apply_stock_movement(conn, input, true)
}

pub fn stock_out(conn: &mut Connection, input: StockMovementInput) -> AppResult<InventoryItemRecord> {
    apply_stock_movement(conn, input, false)
}

pub fn stock_in_in_tx(conn: &Connection, input: StockMovementInput) -> AppResult<InventoryItemRecord> {
    apply_stock_movement_in_tx(conn, input, true)
}

pub fn stock_out_in_tx(conn: &Connection, input: StockMovementInput) -> AppResult<InventoryItemRecord> {
    apply_stock_movement_in_tx(conn, input, false)
}

pub fn get_movement_history(
    conn: &Connection,
    item_id: Option<&str>,
    page: Option<i64>,
    limit: Option<i64>,
) -> AppResult<PaginatedResponse<InventoryMovementRecord>> {
    let page = page.unwrap_or(1).max(1);
    let limit = limit.unwrap_or(50).clamp(1, 200);
    let offset = (page - 1) * limit;

    let (where_sql, bind_vals): (String, Vec<SqlValue>) =
        if let Some(id) = item_id.map(str::trim).filter(|s| !s.is_empty()) {
            (
                "WHERE it.item_id = ?1".to_string(),
                vec![SqlValue::Text(id.to_string())],
            )
        } else {
            (String::new(), Vec::new())
        };

    let count_sql = format!("SELECT COUNT(*) FROM inventory_transactions it {where_sql}");
    let total: i64 = conn.query_row(
        &count_sql,
        rusqlite::params_from_iter(bind_vals.iter()),
        |r| r.get(0),
    )?;

    let mut page_params = bind_vals;
    let lim_idx = page_params.len() + 1;
    let off_idx = page_params.len() + 2;
    page_params.push(SqlValue::Integer(limit));
    page_params.push(SqlValue::Integer(offset));

    let sql = format!(
        "SELECT it.id, it.txn_code, it.item_id, ii.name, it.action, it.reason,
                it.quantity_milli, it.previous_stock_milli, it.new_stock_milli,
                it.notes, it.created_at
         FROM inventory_transactions it
         JOIN inventory_items ii ON ii.id = it.item_id
         {where_sql}
         ORDER BY it.created_at_epoch_ms DESC, it.id DESC
         LIMIT ?{lim_idx} OFFSET ?{off_idx}"
    );

    let mut stmt = conn.prepare(&sql)?;
    let data = stmt
        .query_map(rusqlite::params_from_iter(page_params.iter()), |r| {
            Ok(InventoryMovementRecord {
                id: r.get(0)?,
                txn_code: r.get(1)?,
                item_id: r.get(2)?,
                item_name: r.get(3)?,
                action: r.get(4)?,
                reason: r.get(5)?,
                quantity_milli: r.get(6)?,
                previous_stock_milli: r.get(7)?,
                new_stock_milli: r.get(8)?,
                notes: r.get(9)?,
                created_at: r.get(10)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let total_pages = if total == 0 {
        1
    } else {
        (total + limit - 1) / limit
    };

    Ok(PaginatedResponse {
        data,
        total,
        page,
        limit,
        total_pages,
    })
}

pub fn archive_inventory_item(conn: &Connection, item_id: &str) -> AppResult<()> {
    let now_str = Utc::now().to_rfc3339();
    let changed = conn.execute(
        "UPDATE inventory_items SET is_archived = 1, updated_at = ?1 WHERE id = ?2 AND is_archived = 0",
        params![now_str, item_id],
    )?;
    if changed == 0 {
        return Err(AppError::NotFound(
            "Inventory item not found or already archived".into(),
        ));
    }
    conn.execute(
        "INSERT INTO audit_log (action, entity_type, entity_id, details_json, created_at)
         VALUES ('STOCK_ITEM_ARCHIVED', 'inventory_items', ?1, '{}', ?2)",
        params![item_id, now_str],
    )?;
    Ok(())
}
