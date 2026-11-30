// ============================================================
// src-tauri/src/services/expenses.rs
// Expense management — V1.2
// ============================================================

use crate::error::AppResult;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateExpenseInput {
    pub expense_date: String,
    pub expense_date_epoch_ms: i64,
    pub category: String,
    pub description: String,
    pub amount_paise: i64,
    pub payment_method: String,
    pub vendor_name: String,
    pub receipt_attachment_id: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpenseRecord {
    pub id: String,
    pub expense_date: String,
    pub expense_date_epoch_ms: i64,
    pub category: String,
    pub description: String,
    pub amount_paise: i64,
    pub payment_method: String,
    pub vendor_name: String,
    pub receipt_attachment_id: Option<String>,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpenseListResponse {
    pub expenses: Vec<ExpenseRecord>,
    pub total_count: i64,
    pub total_amount_paise: i64,
}

pub fn create_expense(conn: &Connection, input: CreateExpenseInput) -> AppResult<ExpenseRecord> {
    if input.amount_paise <= 0 {
        return Err(crate::error::AppError::Validation(
            "Expense amount must be greater than zero.".into(),
        ));
    }

    let valid_categories = [
        "RENT", "ELECTRICITY", "TRANSPORT", "MAINTENANCE",
        "WAGES", "PURCHASE_FREIGHT", "OTHER",
    ];
    if !valid_categories.contains(&input.category.as_str()) {
        return Err(crate::error::AppError::Validation(
            format!("Invalid expense category: {}", input.category),
        ));
    }

    let id = Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO expenses (
            id, expense_date, expense_date_epoch_ms,
            category, description, amount_paise,
            payment_method, vendor_name,
            receipt_attachment_id, notes,
            created_at, updated_at
        ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
        params![
            id,
            input.expense_date,
            input.expense_date_epoch_ms,
            input.category,
            input.description,
            input.amount_paise,
            input.payment_method,
            input.vendor_name,
            input.receipt_attachment_id,
            input.notes,
            now,
        ],
    )?;

    Ok(ExpenseRecord {
        id,
        expense_date: input.expense_date,
        expense_date_epoch_ms: input.expense_date_epoch_ms,
        category: input.category,
        description: input.description,
        amount_paise: input.amount_paise,
        payment_method: input.payment_method,
        vendor_name: input.vendor_name,
        receipt_attachment_id: input.receipt_attachment_id,
        notes: input.notes,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub fn list_expenses(
    conn: &Connection,
    category: Option<&str>,
    start_epoch_ms: Option<i64>,
    end_epoch_ms: Option<i64>,
    page: i64,
    limit: i64,
) -> AppResult<ExpenseListResponse> {
    let offset = (page - 1).max(0) * limit;

    let mut conditions = vec!["1=1".to_string()];
    if let Some(cat) = category {
        conditions.push(format!("category = '{}'", cat.replace('\'', "''")));
    }
    if let Some(start) = start_epoch_ms {
        conditions.push(format!("expense_date_epoch_ms >= {}", start));
    }
    if let Some(end) = end_epoch_ms {
        conditions.push(format!("expense_date_epoch_ms <= {}", end));
    }
    let where_clause = conditions.join(" AND ");

    let total_count: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM expenses WHERE {}", where_clause),
        [],
        |r| r.get(0),
    ).unwrap_or(0);

    let total_amount_paise: i64 = conn.query_row(
        &format!("SELECT COALESCE(SUM(amount_paise),0) FROM expenses WHERE {}", where_clause),
        [],
        |r| r.get(0),
    ).unwrap_or(0);

    let mut stmt = conn.prepare(&format!(
        "SELECT id, expense_date, expense_date_epoch_ms,
                category, description, amount_paise,
                payment_method, vendor_name,
                receipt_attachment_id, notes,
                created_at, updated_at
         FROM expenses
         WHERE {}
         ORDER BY expense_date_epoch_ms DESC, created_at DESC
         LIMIT {} OFFSET {}",
        where_clause, limit, offset
    ))?;

    let expenses = stmt.query_map([], |r| {
        Ok(ExpenseRecord {
            id: r.get(0)?,
            expense_date: r.get(1)?,
            expense_date_epoch_ms: r.get(2)?,
            category: r.get(3)?,
            description: r.get(4)?,
            amount_paise: r.get(5)?,
            payment_method: r.get(6)?,
            vendor_name: r.get(7)?,
            receipt_attachment_id: r.get(8)?,
            notes: r.get(9)?,
            created_at: r.get(10)?,
            updated_at: r.get(11)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok(ExpenseListResponse { expenses, total_count, total_amount_paise })
}

pub fn delete_expense(conn: &Connection, id: &str) -> AppResult<()> {
    let affected = conn.execute("DELETE FROM expenses WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(crate::error::AppError::NotFound("Expense not found.".into()));
    }
    Ok(())
}
