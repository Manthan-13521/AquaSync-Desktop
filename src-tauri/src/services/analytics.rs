//! Analytics service — Dashboard KPIs and Advanced Business Intelligence.
//!
//! All currency values are integer `i64` paise; all IST boundaries use `chrono_tz::Asia::Kolkata`.
//! Consistently matches `PAYMENT` with `transaction_type IN ('paid', 'sent')` for disbursements.

use crate::error::{AppError, AppResult};
use crate::models::{
    AdvancedAnalyticsResponse, CustomerInsightPoint, DashboardStatsResponse, MethodBreakdownPoint,
    ProductStatPoint, TransactionFilter, TransactionRecord, TrendPoint, YearlyMonthPoint,
};
use crate::services::ledger::list_transactions;
use crate::services::{ist_month_range_ms, ist_today_range_ms, ist_year_range_ms};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Asia::Kolkata;
use rusqlite::{params, Connection};

pub fn get_dashboard_stats(conn: &Connection) -> AppResult<DashboardStatsResponse> {
    let now = Utc::now();
    let (day_start, now_ms) = ist_today_range_ms(now);
    let (month_start, _) = ist_month_range_ms(now);
    let (year_start, _) = ist_year_range_ms(now);

    let daily_sales_paise: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_paise), 0)
         FROM transactions
         WHERE category = 'SALE' AND transaction_type = 'sent'
           AND tx_date_epoch_ms BETWEEN ?1 AND ?2",
        params![day_start, now_ms],
        |r| r.get(0),
    )?;

    let monthly_sales_paise: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_paise), 0)
         FROM transactions
         WHERE category = 'SALE' AND transaction_type = 'sent'
           AND tx_date_epoch_ms BETWEEN ?1 AND ?2",
        params![month_start, now_ms],
        |r| r.get(0),
    )?;

    let yearly_sales_paise: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_paise), 0)
         FROM transactions
         WHERE category = 'SALE' AND transaction_type = 'sent'
           AND tx_date_epoch_ms BETWEEN ?1 AND ?2",
        params![year_start, now_ms],
        |r| r.get(0),
    )?;

    let total_receivables_paise: i64 = conn.query_row(
        "SELECT COALESCE(SUM(current_due_paise), 0) FROM customers WHERE current_due_paise > 0",
        [],
        |r| r.get(0),
    )?;

    let low_stock_alert_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM inventory_items
         WHERE is_archived = 0 AND current_stock_milli <= minimum_stock_milli",
        [],
        |r| r.get(0),
    )?;

    let recent_sales: Vec<TransactionRecord> = list_transactions(
        conn,
        &TransactionFilter {
            customer_id: None,
            start_date: None,
            end_date: None,
            only_payments: Some(false),
            category: Some("SALE".to_string()),
            page: Some(1),
            limit: Some(5),
        },
    )?
    .data;

    let recent_payments: Vec<TransactionRecord> = list_transactions(
        conn,
        &TransactionFilter {
            customer_id: None,
            start_date: None,
            end_date: None,
            only_payments: Some(false),
            category: Some("PAYMENT_OR_SPLIT".to_string()),
            page: Some(1),
            limit: Some(5),
        },
    )?
    .data;

    Ok(DashboardStatsResponse {
        daily_sales_paise,
        monthly_sales_paise,
        yearly_sales_paise,
        total_receivables_paise,
        low_stock_alert_count,
        recent_sales,
        recent_payments,
    })
}

fn ist_day_bounds_ms(date: NaiveDate) -> AppResult<(i64, i64)> {
    let start = Kolkata
        .from_local_datetime(&date.and_time(NaiveTime::MIN))
        .earliest()
        .ok_or_else(|| AppError::Internal("Invalid IST date".into()))?
        .with_timezone(&Utc)
        .timestamp_millis();
    let end = Kolkata
        .from_local_datetime(&(date + Duration::days(1)).and_time(NaiveTime::MIN))
        .earliest()
        .ok_or_else(|| AppError::Internal("Invalid IST date".into()))?
        .with_timezone(&Utc)
        .timestamp_millis()
        - 1;
    Ok((start, end))
}

fn ist_month_bounds_ms(year: i32, month: u32) -> AppResult<(i64, i64)> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)
        .ok_or_else(|| AppError::Internal("Invalid year/month".into()))?;
    let next_first = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .ok_or_else(|| AppError::Internal("Invalid next month".into()))?;

    let start = Kolkata
        .from_local_datetime(&first.and_time(NaiveTime::MIN))
        .earliest()
        .ok_or_else(|| AppError::Internal("Invalid IST month start".into()))?
        .with_timezone(&Utc)
        .timestamp_millis();
    let end = Kolkata
        .from_local_datetime(&next_first.and_time(NaiveTime::MIN))
        .earliest()
        .ok_or_else(|| AppError::Internal("Invalid IST month end".into()))?
        .with_timezone(&Utc)
        .timestamp_millis()
        - 1;
    Ok((start, end))
}

fn query_range_summary(
    conn: &Connection,
    start_ms: i64,
    end_ms: i64,
    start_date_str: &str,
    end_date_str: &str,
) -> AppResult<(i64, i64, i64, i64)> {
    // Returns (revenue_paise, expenses_paise, cash_in_paise, cash_out_paise)
    let (revenue, purchase_in, sale_paid_in, sale_paid_out, pay_in, pay_out): (
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN category='SALE' AND transaction_type='sent' THEN amount_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN category='SALE' AND transaction_type='received' THEN amount_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN category='SALE' AND transaction_type='sent' THEN paid_amount_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN category='SALE' AND transaction_type='received' THEN paid_amount_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN category='PAYMENT' AND transaction_type='received' THEN amount_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN category='PAYMENT' AND transaction_type IN ('paid','sent') THEN amount_paise ELSE 0 END), 0)
         FROM transactions
         WHERE tx_date_epoch_ms BETWEEN ?1 AND ?2",
        params![start_ms, end_ms],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        },
    )?;

    // Labour payments within date range (paid_at stored as YYYY-MM-DD or RFC3339 prefix)
    let labour_paid: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_paise), 0)
         FROM labour_payments
         WHERE substr(paid_at, 1, 10) BETWEEN ?1 AND ?2",
        params![start_date_str, end_date_str],
        |r| r.get(0),
    )?;

    let expenses = purchase_in + labour_paid;
    let cash_in = pay_in + sale_paid_in;
    let cash_out = pay_out + sale_paid_out + labour_paid;

    Ok((revenue, expenses, cash_in, cash_out))
}

pub fn get_advanced_analytics(
    conn: &Connection,
    timeframe: &str,
) -> AppResult<AdvancedAnalyticsResponse> {
    let now = Utc::now();
    let now_ist = now.with_timezone(&Kolkata);
    let today = now_ist.date_naive();
    let end_date_str = today.format("%Y-%m-%d").to_string();
    let (_, now_end_ms) = ist_day_bounds_ms(today)?;

    let (range_start_ms, start_date_str, days_count, use_monthly_trend) = match timeframe {
        "7d" => {
            let start_date = today - Duration::days(6);
            let (s_ms, _) = ist_day_bounds_ms(start_date)?;
            (s_ms, start_date.format("%Y-%m-%d").to_string(), 7i64, false)
        }
        "yearly" | "12m" => {
            let jan1 = NaiveDate::from_ymd_opt(today.year(), 1, 1).unwrap();
            let (s_ms, _) = ist_day_bounds_ms(jan1)?;
            (s_ms, jan1.format("%Y-%m-%d").to_string(), 12i64, true)
        }
        _ => {
            let start_date = today - Duration::days(29);
            let (s_ms, _) = ist_day_bounds_ms(start_date)?;
            (s_ms, start_date.format("%Y-%m-%d").to_string(), 30i64, false)
        }
    };

    let (total_revenue_paise, total_expenses_paise, cash_in_paise, cash_out_paise) =
        query_range_summary(conn, range_start_ms, now_end_ms, &start_date_str, &end_date_str)?;
    let net_profit_paise = total_revenue_paise - total_expenses_paise;
    let current_cash_flow_paise = cash_in_paise - cash_out_paise;

    let total_receivables_paise: i64 = conn.query_row(
        "SELECT COALESCE(SUM(current_due_paise), 0) FROM customers WHERE current_due_paise > 0",
        [],
        |r| r.get(0),
    )?;
    let total_payables_paise: i64 = conn.query_row(
        "SELECT COALESCE(SUM(-current_due_paise), 0) FROM customers WHERE current_due_paise < 0",
        [],
        |r| r.get(0),
    )?;

    // Trend points
    let mut trend_data = Vec::new();
    if use_monthly_trend {
        for m in 1..=12u32 {
            let (m_start, m_end) = ist_month_bounds_ms(today.year(), m)?;
            let first = NaiveDate::from_ymd_opt(today.year(), m, 1).unwrap();
            let last_day = if m == 12 {
                NaiveDate::from_ymd_opt(today.year(), 12, 31).unwrap()
            } else {
                NaiveDate::from_ymd_opt(today.year(), m + 1, 1).unwrap() - Duration::days(1)
            };
            let (rev, exp, _, _) = query_range_summary(
                conn,
                m_start,
                m_end,
                &first.format("%Y-%m-%d").to_string(),
                &last_day.format("%Y-%m-%d").to_string(),
            )?;
            trend_data.push(TrendPoint {
                date: first.format("%b").to_string(),
                revenue_paise: rev,
                expenses_paise: exp,
                profit_paise: rev - exp,
            });
        }
    } else {
        for i in (0..days_count).rev() {
            let d = today - Duration::days(i);
            let (d_start, d_end) = ist_day_bounds_ms(d)?;
            let d_str = d.format("%Y-%m-%d").to_string();
            let (rev, exp, _, _) = query_range_summary(conn, d_start, d_end, &d_str, &d_str)?;
            trend_data.push(TrendPoint {
                date: d.format("%d %b").to_string(),
                revenue_paise: rev,
                expenses_paise: exp,
                profit_paise: rev - exp,
            });
        }
    }

    // Yearly report (12 calendar months of current IST year)
    let mut yearly_report = Vec::with_capacity(12);
    let mut prev_rev: Option<i64> = None;
    for m in 1..=12u32 {
        let (m_start, m_end) = ist_month_bounds_ms(today.year(), m)?;
        let first = NaiveDate::from_ymd_opt(today.year(), m, 1).unwrap();
        let last_day = if m == 12 {
            NaiveDate::from_ymd_opt(today.year(), 12, 31).unwrap()
        } else {
            NaiveDate::from_ymd_opt(today.year(), m + 1, 1).unwrap() - Duration::days(1)
        };
        let (rev, exp, _, _) = query_range_summary(
            conn,
            m_start,
            m_end,
            &first.format("%Y-%m-%d").to_string(),
            &last_day.format("%Y-%m-%d").to_string(),
        )?;
        let growth_pct = match prev_rev {
            Some(pr) if pr > 0 => ((rev - pr) as f64 / pr as f64) * 100.0,
            _ => 0.0,
        };
        prev_rev = Some(rev);
        yearly_report.push(YearlyMonthPoint {
            month: first.format("%b").to_string(),
            revenue_paise: rev,
            profit_paise: rev - exp,
            growth_pct: (growth_pct * 10.0).round() / 10.0,
        });
    }

    // Top 5 customers by sales revenue in timeframe (fallback to lifetime purchase if needed)
    let mut stmt_top_c = conn.prepare(
        "SELECT c.id, c.name,
                COALESCE(SUM(CASE WHEN t.category='SALE' AND t.transaction_type='sent'
                                  AND t.tx_date_epoch_ms BETWEEN ?1 AND ?2
                                  THEN t.amount_paise ELSE 0 END), 0) AS range_rev,
                c.current_due_paise
         FROM customers c
         LEFT JOIN transactions t ON t.customer_id = c.id
         GROUP BY c.id
         ORDER BY range_rev DESC, c.total_purchase_paise DESC
         LIMIT 5",
    )?;
    let top_customers = stmt_top_c
        .query_map(params![range_start_ms, now_end_ms], |r| {
            Ok(CustomerInsightPoint {
                id: r.get(0)?,
                name: r.get(1)?,
                total_purchase_paise: r.get(2)?,
                current_due_paise: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Highest pending dues
    let mut stmt_pending = conn.prepare(
        "SELECT id, name, total_purchase_paise, current_due_paise
         FROM customers
         WHERE current_due_paise > 0
         ORDER BY current_due_paise DESC
         LIMIT 5",
    )?;
    let highest_pending = stmt_pending
        .query_map([], |r| {
            Ok(CustomerInsightPoint {
                id: r.get(0)?,
                name: r.get(1)?,
                total_purchase_paise: r.get(2)?,
                current_due_paise: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Product stats (Top 6 and Least performing 5)
    let mut stmt_prod = conn.prepare(
        "SELECT ti.name,
                COALESCE(SUM((ti.qty_milli * ti.price_paise + 500) / 1000), 0) AS rev,
                COALESCE(SUM(ti.qty_milli), 0) AS sold_milli
         FROM transaction_items ti
         JOIN transactions t ON t.id = ti.transaction_id
         WHERE t.category = 'SALE' AND t.transaction_type = 'sent'
           AND t.tx_date_epoch_ms BETWEEN ?1 AND ?2
         GROUP BY LOWER(ti.name)
         ORDER BY rev DESC",
    )?;
    let all_products = stmt_prod
        .query_map(params![range_start_ms, now_end_ms], |r| {
            Ok(ProductStatPoint {
                name: r.get(0)?,
                total_revenue_paise: r.get(1)?,
                total_sold_milli: r.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let top_products: Vec<ProductStatPoint> = all_products.iter().take(6).cloned().collect();
    let least_performing_products: Vec<ProductStatPoint> = if all_products.len() > 6 {
        all_products.iter().rev().take(5).cloned().collect()
    } else {
        all_products.iter().rev().cloned().collect()
    };

    // Total payments received & given (matches cash_in / cash_out without double counting labour)
    let (total_payments_received_paise, total_payments_given_paise): (i64, i64) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN category='PAYMENT' AND transaction_type='received' THEN amount_paise
                              WHEN category='SALE' AND transaction_type='sent' THEN paid_amount_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN category='PAYMENT' AND transaction_type IN ('paid','sent') THEN amount_paise
                              WHEN category='SALE' AND transaction_type='received' THEN paid_amount_paise ELSE 0 END), 0)
         FROM transactions
         WHERE tx_date_epoch_ms BETWEEN ?1 AND ?2",
        params![range_start_ms, now_end_ms],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    // Methods breakdown
    let mut stmt_methods = conn.prepare(
        "SELECT COALESCE(payment_method, 'cash') AS method, COALESCE(SUM(amount_paise), 0) AS total
         FROM transactions
         WHERE category = 'PAYMENT' AND transaction_type = 'received'
           AND tx_date_epoch_ms BETWEEN ?1 AND ?2
         GROUP BY COALESCE(payment_method, 'cash')
         ORDER BY total DESC",
    )?;
    let methods_breakdown = stmt_methods
        .query_map(params![range_start_ms, now_end_ms], |r| {
            Ok(MethodBreakdownPoint {
                method: r.get(0)?,
                total_paise: r.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let profit_margin_pct = if total_revenue_paise > 0 {
        ((net_profit_paise as f64 / total_revenue_paise as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    let receivable_ratio_pct = if total_revenue_paise > 0 {
        ((total_receivables_paise as f64 / total_revenue_paise as f64) * 1000.0)
            .round()
            .min(1000.0)
            / 10.0
    } else if total_receivables_paise > 0 {
        100.0
    } else {
        0.0
    };
    let cash_flow_status = if current_cash_flow_paise > 0 {
        "Positive".to_string()
    } else if current_cash_flow_paise == 0 {
        "Neutral".to_string()
    } else {
        "Negative".to_string()
    };

    Ok(AdvancedAnalyticsResponse {
        total_revenue_paise,
        total_expenses_paise,
        net_profit_paise,
        total_receivables_paise,
        total_payables_paise,
        current_cash_flow_paise,
        cash_in_paise,
        cash_out_paise,
        trend_data,
        yearly_report,
        top_customers,
        highest_pending,
        top_products,
        least_performing_products,
        total_payments_received_paise,
        total_payments_given_paise,
        methods_breakdown,
        profit_margin_pct,
        receivable_ratio_pct,
        cash_flow_status,
    })
}
