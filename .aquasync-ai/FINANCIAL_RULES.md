# Financial Rules & Exact Accounting Conventions

Preserve all V1 calculations in integer `i64` paise (`₹1 = 100`) and milli-units (`1.000 = 1000`):

1. **Line Amount Formula:**
   `line_paise = (qty_milli * price_paise + 500) / 1000` (checked arithmetic, no float drift).
2. **Sale Total:**
   `total_paise = sum(line_paise) + transportation_cost_paise`
   Constraint: `0 <= paid_amount_paise <= total_paise`. Never assume a sale is automatically paid (`paidAmountPaise: 0` unless explicitly paid inline on invoice/bill).
3. **Customer Balance Invariant (`current_due_paise`):**
   `balance = (product_sent - product_received) - (payment_received - payment_given)`
   - `SALE sent` (Products Sent to Customer): adds `+(total - paid_inline)` to customer receivable.
   - `SALE received` (Incoming Purchase/Return from Party): adds `-(total - paid_inline)` to customer balance.
   - `PAYMENT received` (Payment Received from Customer): adds `-amount` to receivable.
   - `PAYMENT paid` or `sent` (Payment Given to Party): adds `+amount` to balance.
   Positive balance = amount owed **to** the business (Receivable); negative = amount owed **by** the business (Payable/Credit).
4. **Stock Movements:**
   - Do **not** assume `SALE` or `PAYMENT` auto-adjusts `inventory_items` unless an explicit `stock_in` or `stock_out` operation is included (matching V1 manual stock model).
   - Valid `reason` values: `OPENING_STOCK`, `PURCHASE`, `SALE`, `CONSUMPTION`, `DAMAGE`, `WASTAGE`, `RETURN`, `ADJUSTMENT`.
   - `stock_out` fails cleanly if `quantityMilli > currentStockMilli` (no negative stock).
5. **Labour Wages:**
   - Monthly earned = `((present_days * 2 + half_days) * daily_salary_paise) / 2`.
6. **GST Tax Rates:**
   - Stored in integer basis points (`9% = 900`, `18% = 1800`): `tax_paise = (taxable_paise * rate_bps + 5000) / 10000`.
7. **Corrections:**
   - Never hard-delete committed transactions. Use `compensating_reversal` pointing to `originalTransactionId`, plus a new corrected entry if needed.
