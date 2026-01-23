# Budget Logic Reference

## Overview

How Shellout calculates budget columns and determines funding status.

## Key Concepts

### Obligations

The total amount reserved for obligations:

```
obligations = scheduled_due + scheduled_savings_needed + target_needed
```

- **scheduled_due**: Payments due THIS month from scheduled transactions
- **scheduled_savings_needed**: Monthly contribution to save for future scheduled payments
- **target_needed**: Monthly contribution towards savings targets

### Available

What you can freely spend without dipping into reserved funds:

```
available = max(0, net + budget - obligations)
```

Rollover is committed savings for scheduled payments and is NOT included in the available calculation. Only this month's contribution (net + budget) minus obligations determines what's available. If obligations exceed this month's contribution, available is 0 (not negative).

When behind on savings, the catch-up is distributed across remaining months via `scheduled_savings_needed`. The available amount reflects what you can spend from THIS month's budget while staying on track with the distributed catch-up plan.

### Needed

The minimum amount that should be budgeted to cover all commitments:

```
needed = (scheduled_due + scheduled_savings_needed + target_needed - net).max(0)
```

Note: This uses SUM of all commitments, not MAX.

### Scheduled Savings Needed

The monthly contribution needed for scheduled transactions due in future months.

**Calculation modes:**

1. **Current month (catch-up)**: When viewing the current month, calculates how much you need to save based on actual accumulated savings:
   ```
   remaining = amount - accumulated_savings
   savings_needed = remaining / months_until_due
   ```

2. **Historical/Future months (steady-state)**: Uses the steady-state contribution rate:
   ```
   savings_needed = amount * occurrences_per_month
   ```

**Example**: Quarterly $300 + Yearly $1200 in same category:
- Quarterly steady-state: $300 × (1/3) = $100/month
- Yearly steady-state: $1200 × (1/12) = $100/month
- **Total savings_needed: $200/month**

When behind on savings (current month only):
- Quarterly $300 with $0 saved, 2 months to go: $300 / 2 = **$150/month** (catch-up)

### Recurrence Rates

| Recurrence  | Occurrences/Month |
|-------------|-------------------|
| Weekly      | 52/12 ≈ 4.33      |
| Biweekly    | 26/12 ≈ 2.17      |
| Monthly     | 1                 |
| Bimonthly   | 1/2 = 0.5         |
| Quarterly   | 1/3 ≈ 0.33        |
| Semiannual  | 1/6 ≈ 0.17        |
| Yearly      | 1/12 ≈ 0.08       |

## Column Definitions

| Column       | Description                                        | Color                                |
|--------------|----------------------------------------------------|--------------------------------------|
| **Budget**   | Amount budgeted for this category this month       | white                                |
| **Activity** | Net spending (Inflow - Outflow)                    | red < 0, white = 0, green > 0        |
| **Obligations**| Money reserved for scheduled transactions/targets  | grey                                 |
| **Available**| What you can freely spend (Balance - Obligations)    | red < 0, white = 0, green > 0        |
| **Status ●** | Funding status indicator                           | red/yellow/green based on needs      |

## Status Indicator Logic

The colored dot (●) shows funding status:

- **Red (Critical)**:
  - Available is negative, OR
  - Balance can't cover this month's scheduled payments

- **Yellow (Warning)**:
  - Can cover scheduled payments
  - But can't cover all obligations amounts (savings + targets)

- **Green (Funded)**:
  - Fully funded
  - Available covers all obligations amounts

## Calculation Flow

```
Transactions
     ↓
┌─────────────────────────────────────────────┐
│ calculate_monthly_totals()                  │
│ - Groups by category                        │
│ - Calculates inflow, outflow per category   │
└─────────────────────────────────────────────┘
     ↓
┌─────────────────────────────────────────────┐
│ create_category_sums()                      │
│ - Adds rollover from previous months        │
│ - Calculates scheduled_due (this month)     │
│ - Calculates scheduled_savings_needed       │
│ - Calculates target_needed                  │
└─────────────────────────────────────────────┘
     ↓
┌─────────────────────────────────────────────────────┐
│ CategorySum methods                                 │
│ - net() = inflow - outflow                          │
│ - balance() = rollover + net + budget               │
│ - obligations() = due + savings + target            │
│ - available() = max(0, net + budget - obligations)  │
│ - needed() = (obligations - rollover - net).max(0)  │
│ - balance_urgency() → Red/Yellow/Green              │
└─────────────────────────────────────────────────────┘
     ↓
Display in Budget View
```

## Implementation Details

### accumulated_savings

For catch-up calculations, `accumulated_savings` represents money already set aside:

```rust
let accumulated_savings = (rollover + net).max(Decimal::ZERO);
```

This includes:
- Rollover from previous months (positive surplus)
- Net activity this month (positive = inflow > outflow)

### Exclusions from scheduled_savings_needed

The following are excluded from scheduled_savings_needed:
- **Once recurrence**: One-time payments are handled by scheduled_due when due
- **Positive amounts (inflows)**: Only outflows require saving
- **Schedules due this month**: Handled by scheduled_due instead
- **Schedules before creation date**: Can't calculate savings for schedules that didn't exist yet
- **Monthly or more frequent recurrences (current month)**: Weekly, biweekly, and monthly payments don't require "saving up" - the regular monthly budget naturally covers them. This prevents negative Available when you've already paid this month's bill.

### Why SUM instead of MAX for needed()

Previously, `needed()` used MAX of the three commitment types. This was incorrect because:

- A category might have scheduled_due=100, savings=50, target=30
- With MAX: needed = max(100, 50, 30) - net = 100 - net
- With SUM: needed = (100 + 50 + 30) - net = 180 - net

The SUM correctly represents that you need to cover ALL commitments, not just the largest one.
