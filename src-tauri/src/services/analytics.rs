//! Analytics service — Dashboard KPIs and Advanced Business Intelligence.
//!
//! All currency values are integer `i64` paise; all IST boundaries use `chrono_tz::Asia::Kolkata`.
//! Uses single-pass covering-index queries and partial indexes so 3.325M+ rows stay fast.

use crate::error::{AppError, AppResult};
use crate::models::{
    AdvancedAnalyticsResponse, CustomerInsightPoint, DashboardStatsResponse, MethodBreakdownPoint,
    ProductStatPoint, TransactionItemDto, TransactionRecord, TrendPoint, YearlyMonthPoint,
};
use crate::services::{ist_month_range_ms, ist_today_range_ms, ist_year_range_ms};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Asia::Kolkata;
use rusqlite::{params, Connection};
use std::collections::HashMap;

fn fetch_recent_limit(conn: &Connection, sql: &str, load_items: bool) -> AppResult<Vec<TransactionRecord>> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt
        .query_map([], |r| {
            Ok(TransactionRecord {
                id: r.get(0)?,
                customer_id: r.get(1)?,
                customer_name: r.get(2)?,
                tx_date: r.get(3)?,
                category: r.get(4)?,
                transaction_type: r.get(5)?,
                amount_paise: r.get(6)?,
                paid_amount_paise: r.get(7)?,
                transportation_cost_paise: r.get(8)?,
                payment_method: r.get(9)?,
                notes: r.get(10)?,
                receipt_attachment_id: r.get(11)?,
                items: Vec::new(),
                created_at: r.get(12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    if load_items {
        let mut item_stmt = conn.prepare(
            "SELECT name, qty_milli, price_paise FROM transaction_items WHERE transaction_id = ?1 ORDER BY line_order ASC",
        )?;
        for rec in &mut rows {
            if rec.category == "SALE" {
                rec.items = item_stmt
                    .query_map([&rec.id], |ir| {
                        Ok(TransactionItemDto {
                            name: ir.get(0)?,
                            qty_milli: ir.get(1)?,
                            price_paise: ir.get(2)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
            }
        }
    }
    Ok(rows)
}

pub fn get_dashboard_stats(conn: &Connection) -> AppResult<DashboardStatsResponse> {
    let now = Utc::now();
    let (day_start, now_ms) = ist_today_range_ms(now);
    let (month_start, _) = ist_month_range_ms(now);
    let (year_start, _) = ist_year_range_ms(now);

    // Single pass over covering index idx_tx_analytics_cov for daily/monthly/yearly totals
    let (daily_sales_paise, monthly_sales_paise, yearly_sales_paise): (i64, i64, i64) =
        conn.query_row(
            "SELECT
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms >= ?1 THEN amount_paise ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms >= ?2 THEN amount_paise ELSE 0 END), 0),
                COALESCE(SUM(amount_paise), 0)
             FROM transactions
             WHERE category = 'SALE' AND transaction_type = 'sent'
               AND tx_date_epoch_ms BETWEEN ?3 AND ?4",
            params![day_start, month_start, year_start, now_ms],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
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

    // Top 5 recent sales without full-table COUNT(*)
    let recent_sales = fetch_recent_limit(
        conn,
        "SELECT t.id, t.customer_id, c.name, t.tx_date, t.category, t.transaction_type,
                t.amount_paise, t.paid_amount_paise, t.transportation_cost_paise,
                t.payment_method, t.notes, t.receipt_attachment_id, t.created_at
         FROM transactions t
         JOIN customers c ON c.id = t.customer_id
         WHERE t.category = 'SALE'
         ORDER BY t.tx_date_epoch_ms DESC, t.created_at DESC, t.id DESC
         LIMIT 5",
        true,
    )?;

    // Top 5 recent payments using partial index idx_tx_cashflow_partial without COUNT(*)
    let recent_payments = fetch_recent_limit(
        conn,
        "SELECT t.id, t.customer_id, c.name, t.tx_date, t.category, t.transaction_type,
                t.amount_paise, t.paid_amount_paise, t.transportation_cost_paise,
                t.payment_method, t.notes, t.receipt_attachment_id, t.created_at
         FROM transactions t
         JOIN customers c ON c.id = t.customer_id
         WHERE t.category = 'PAYMENT' OR (t.category = 'SALE' AND t.paid_amount_paise > 0)
         ORDER BY t.tx_date_epoch_ms DESC, t.created_at DESC, t.id DESC
         LIMIT 5",
        false,
    )?;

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

fn ist_year_bounds_ms(year: i32) -> AppResult<(i64, i64)> {
    let jan1 = NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
    let next_jan1 = NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap();
    let start = Kolkata
        .from_local_datetime(&jan1.and_time(NaiveTime::MIN))
        .earliest()
        .ok_or_else(|| AppError::Internal("Invalid year start".into()))?
        .with_timezone(&Utc)
        .timestamp_millis();
    let end = Kolkata
        .from_local_datetime(&next_jan1.and_time(NaiveTime::MIN))
        .earliest()
        .ok_or_else(|| AppError::Internal("Invalid year end".into()))?
        .with_timezone(&Utc)
        .timestamp_millis()
        - 1;
    Ok((start, end))
}

#[derive(Default)]
struct AnalyticsAggregates {
    total_revenue_paise: i64,
    purchase_in_paise: i64,
    sale_paid_in_paise: i64,
    sale_paid_out_paise: i64,
    labour_paid_paise: i64,
    year_buckets: HashMap<String, (i64, i64)>,
    day_buckets: HashMap<String, (i64, i64)>,
}

/// Computes range KPIs, daily buckets, and yearly monthly buckets in a single covering-index pass
/// over `transactions` (SALE) and a single range-indexed pass over `labour_payments`.
fn query_analytics_aggregates(
    conn: &Connection,
    range_start_ms: i64,
    range_end_ms: i64,
    yr_start_ms: i64,
    yr_end_ms: i64,
    start_date_str: &str,
    end_date_str: &str,
    yr_start_str: &str,
    yr_end_str: &str,
    max_scan_next_date: &str,
    include_daily: bool,
) -> AppResult<AnalyticsAggregates> {
    let mut agg = AnalyticsAggregates::default();
    let scan_start_ms = range_start_ms.min(yr_start_ms);
    let scan_end_ms = range_end_ms.max(yr_end_ms);

    let mut stmt = conn.prepare(
        "SELECT tx_date,
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms BETWEEN ?3 AND ?4 AND transaction_type='sent' THEN amount_paise ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms BETWEEN ?3 AND ?4 AND transaction_type='received' THEN amount_paise ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms BETWEEN ?3 AND ?4 AND transaction_type='sent' THEN paid_amount_paise ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms BETWEEN ?3 AND ?4 AND transaction_type='received' THEN paid_amount_paise ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms BETWEEN ?5 AND ?6 AND transaction_type='sent' THEN amount_paise ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tx_date_epoch_ms BETWEEN ?5 AND ?6 AND transaction_type='received' THEN amount_paise ELSE 0 END), 0)
         FROM transactions
         WHERE category = 'SALE' AND transaction_type IN ('sent', 'received')
           AND tx_date_epoch_ms BETWEEN ?1 AND ?2
         GROUP BY tx_date",
    )?;
    let rows = stmt.query_map(
        params![
            scan_start_ms,
            scan_end_ms,
            range_start_ms,
            range_end_ms,
            yr_start_ms,
            yr_end_ms
        ],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
            ))
        },
    )?;
    for r in rows {
        let (tx_date, r_rev, r_pur, r_pin, r_pout, y_rev, y_pur) = r?;
        agg.total_revenue_paise += r_rev;
        agg.purchase_in_paise += r_pur;
        agg.sale_paid_in_paise += r_pin;
        agg.sale_paid_out_paise += r_pout;

        if include_daily && (r_rev != 0 || r_pur != 0) {
            let de = agg.day_buckets.entry(tx_date.clone()).or_insert((0, 0));
            de.0 += r_rev;
            de.1 += r_pur;
        }
        if (y_rev != 0 || y_pur != 0) && tx_date.len() >= 7 {
            let ye = agg.year_buckets.entry(tx_date[..7].to_string()).or_insert((0, 0));
            ye.0 += y_rev;
            ye.1 += y_pur;
        }
    }

    let min_date_str = if start_date_str < yr_start_str {
        start_date_str
    } else {
        yr_start_str
    };
    let mut lab_stmt = conn.prepare(
        "SELECT substr(paid_at, 1, 10) AS dy, COALESCE(SUM(amount_paise), 0)
         FROM labour_payments
         WHERE paid_at >= ?1 AND paid_at < ?2
         GROUP BY dy",
    )?;
    let lab_rows = lab_stmt.query_map(params![min_date_str, max_scan_next_date], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })?;
    for r in lab_rows {
        let (dy, amt) = r?;
        if dy.as_str() >= start_date_str && dy.as_str() <= end_date_str {
            agg.labour_paid_paise += amt;
            if include_daily {
                let de = agg.day_buckets.entry(dy.clone()).or_insert((0, 0));
                de.1 += amt;
            }
        }
        if dy.as_str() >= yr_start_str && dy.as_str() <= yr_end_str && dy.len() >= 7 {
            let ye = agg.year_buckets.entry(dy[..7].to_string()).or_insert((0, 0));
            ye.1 += amt;
        }
    }

    Ok(agg)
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

    let (yr_start_ms, yr_end_ms) = ist_year_bounds_ms(today.year())?;
    let yr_start_str = format!("{:04}-01-01", today.year());
    let yr_end_str = format!("{:04}-12-31", today.year());
    let max_scan_next_date = format!("{:04}-01-01", today.year() + 1);

    let agg = query_analytics_aggregates(
        conn,
        range_start_ms,
        now_end_ms,
        yr_start_ms,
        yr_end_ms,
        &start_date_str,
        &end_date_str,
        &yr_start_str,
        &yr_end_str,
        &max_scan_next_date,
        !use_monthly_trend,
    )?;

    let total_revenue_paise = agg.total_revenue_paise;
    let purchase_in = agg.purchase_in_paise;
    let sale_paid_in = agg.sale_paid_in_paise;
    let sale_paid_out = agg.sale_paid_out_paise;
    let labour_paid = agg.labour_paid_paise;

    let (pay_in, pay_out): (i64, i64) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN transaction_type='received' THEN amount_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN transaction_type IN ('paid','sent') THEN amount_paise ELSE 0 END), 0)
         FROM transactions
         WHERE category = 'PAYMENT' AND transaction_type IN ('received', 'paid', 'sent')
           AND tx_date_epoch_ms BETWEEN ?1 AND ?2",
        params![range_start_ms, now_end_ms],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    let total_expenses_paise = purchase_in + labour_paid;
    let net_profit_paise = total_revenue_paise - total_expenses_paise;
    let cash_in_paise = pay_in + sale_paid_in;
    let cash_out_paise = pay_out + sale_paid_out + labour_paid;
    let current_cash_flow_paise = cash_in_paise - cash_out_paise;

    let (total_receivables_paise, total_payables_paise): (i64, i64) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN current_due_paise > 0 THEN current_due_paise ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN current_due_paise < 0 THEN -current_due_paise ELSE 0 END), 0)
         FROM customers",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    let mut yearly_report = Vec::with_capacity(12);
    let mut prev_rev: Option<i64> = None;
    for m in 1..=12u32 {
        let first = NaiveDate::from_ymd_opt(today.year(), m, 1).unwrap();
        let m_key = format!("{:04}-{:02}", today.year(), m);
        let (rev, exp) = agg.year_buckets.get(&m_key).copied().unwrap_or((0, 0));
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

    let trend_data = if use_monthly_trend {
        yearly_report
            .iter()
            .map(|r| TrendPoint {
                date: r.month.clone(),
                revenue_paise: r.revenue_paise,
                expenses_paise: r.revenue_paise - r.profit_paise,
                profit_paise: r.profit_paise,
            })
            .collect()
    } else {
        let mut pts = Vec::with_capacity(days_count as usize);
        for i in (0..days_count).rev() {
            let d = today - Duration::days(i);
            let d_str = d.format("%Y-%m-%d").to_string();
            let (rev, exp) = agg.day_buckets.get(&d_str).copied().unwrap_or((0, 0));
            pts.push(TrendPoint {
                date: d.format("%d %b").to_string(),
                revenue_paise: rev,
                expenses_paise: exp,
                profit_paise: rev - exp,
            });
        }
        pts
    };

    // Transaction-first CTE for Top 5 customers in range (avoids 25k x 2M nested scan)
    let mut stmt_top_c = conn.prepare(
        "WITH range_cust AS (
            SELECT customer_id, SUM(amount_paise) AS range_rev
            FROM transactions
            WHERE category = 'SALE' AND transaction_type = 'sent'
              AND tx_date_epoch_ms BETWEEN ?1 AND ?2
            GROUP BY customer_id
            ORDER BY range_rev DESC
            LIMIT 5
         )
         SELECT c.id, c.name, rc.range_rev, c.current_due_paise
         FROM range_cust rc
         JOIN customers c ON c.id = rc.customer_id
         ORDER BY rc.range_rev DESC",
    )?;
    let mut top_customers = stmt_top_c
        .query_map(params![range_start_ms, now_end_ms], |r| {
            Ok(CustomerInsightPoint {
                id: r.get(0)?,
                name: r.get(1)?,
                total_purchase_paise: r.get(2)?,
                current_due_paise: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    if top_customers.is_empty() {
        let mut fb = conn.prepare(
            "SELECT id, name, total_purchase_paise, current_due_paise
             FROM customers ORDER BY total_purchase_paise DESC LIMIT 5",
        )?;
        top_customers = fb
            .query_map([], |r| {
                Ok(CustomerInsightPoint {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    total_purchase_paise: r.get(2)?,
                    current_due_paise: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
    }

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

    let mut stmt_prod = conn.prepare(
        "SELECT ti.name,
                COALESCE(SUM((ti.qty_milli * ti.price_paise + 500) / 1000), 0) AS rev,
                COALESCE(SUM(ti.qty_milli), 0) AS sold_milli
         FROM transactions t
         JOIN transaction_items ti ON ti.transaction_id = t.id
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

    let total_payments_received_paise = cash_in_paise;
    let total_payments_given_paise = pay_out + sale_paid_out;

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
