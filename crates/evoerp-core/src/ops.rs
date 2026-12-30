//! Business operations ("ERP 业务语义层" rules). Every function works on a
//! `Database` value in memory; persistence is the caller's job (`Store::save`).

use serde_json::json;
use std::collections::{BTreeMap, HashMap};

use crate::error::{EvoError, Result};
use crate::model::*;

/// Tolerance for float comparisons on quantities and money.
pub const EPS: f64 = 1e-9;

pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn validate_qty(qty: f64) -> Result<()> {
    if !qty.is_finite() || qty <= 0.0 {
        return Err(EvoError::Validation(format!(
            "quantity must be a finite number > 0 (got {qty})"
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Master data
// ---------------------------------------------------------------------------

pub fn create_customer(
    db: &mut Database,
    name: &str,
    contact: &str,
    email: &str,
    phone: &str,
    credit_limit: f64,
) -> Result<Customer> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EvoError::Validation("customer name is required".into()));
    }
    if !credit_limit.is_finite() || credit_limit < 0.0 {
        return Err(EvoError::Validation(
            "credit_limit must be a finite number >= 0".into(),
        ));
    }
    let id = db.alloc_customer_id()?;
    let customer = Customer {
        id,
        name: name.to_string(),
        contact: contact.trim().to_string(),
        email: email.trim().to_string(),
        phone: phone.trim().to_string(),
        credit_limit,
        created_at: now_rfc3339(),
    };
    db.customers.push(customer.clone());
    Ok(customer)
}

pub fn create_supplier(
    db: &mut Database,
    name: &str,
    contact: &str,
    email: &str,
    phone: &str,
) -> Result<Supplier> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EvoError::Validation("supplier name is required".into()));
    }
    let id = db.alloc_supplier_id()?;
    let supplier = Supplier {
        id,
        name: name.to_string(),
        contact: contact.trim().to_string(),
        email: email.trim().to_string(),
        phone: phone.trim().to_string(),
        created_at: now_rfc3339(),
    };
    db.suppliers.push(supplier.clone());
    Ok(supplier)
}

pub fn create_item(
    db: &mut Database,
    sku: &str,
    name: &str,
    uom: &str,
    unit_price: f64,
    reorder_point: f64,
) -> Result<Item> {
    let sku = sku.trim();
    if sku.is_empty() {
        return Err(EvoError::Validation("item sku is required".into()));
    }
    if name.trim().is_empty() {
        return Err(EvoError::Validation("item name is required".into()));
    }
    if db.items.iter().any(|i| i.sku.eq_ignore_ascii_case(sku)) {
        return Err(EvoError::Conflict(format!(
            "item sku '{sku}' already exists"
        )));
    }
    if !unit_price.is_finite() || unit_price < 0.0 {
        return Err(EvoError::Validation(
            "unit_price must be a finite number >= 0".into(),
        ));
    }
    if !reorder_point.is_finite() || reorder_point < 0.0 {
        return Err(EvoError::Validation(
            "reorder_point must be a finite number >= 0".into(),
        ));
    }
    let id = db.alloc_item_id()?;
    let uom = if uom.trim().is_empty() {
        "pcs"
    } else {
        uom.trim()
    };
    let item = Item {
        id,
        sku: sku.to_string(),
        name: name.trim().to_string(),
        uom: uom.to_string(),
        unit_price,
        reorder_point,
        created_at: now_rfc3339(),
    };
    db.items.push(item.clone());
    Ok(item)
}

pub fn create_warehouse(db: &mut Database, name: &str) -> Result<Warehouse> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EvoError::Validation("warehouse name is required".into()));
    }
    if db.warehouses.iter().any(|w| w.name == name) {
        return Err(EvoError::Conflict(format!(
            "warehouse '{name}' already exists"
        )));
    }
    let id = db.alloc_warehouse_id()?;
    let warehouse = Warehouse {
        id,
        name: name.to_string(),
        created_at: now_rfc3339(),
    };
    db.warehouses.push(warehouse.clone());
    Ok(warehouse)
}

// ---------------------------------------------------------------------------
// Lookups
// ---------------------------------------------------------------------------

/// Resolve a customer by id (`CUST-0001`) or by name.
pub fn resolve_customer<'a>(db: &'a Database, reference: &str) -> Result<&'a Customer> {
    let r = reference.trim();
    if r.is_empty() {
        return Err(EvoError::Validation(
            "customer reference is required".into(),
        ));
    }
    if let Some(c) = db.customers.iter().find(|c| c.id.eq_ignore_ascii_case(r)) {
        return Ok(c);
    }
    let exact: Vec<&Customer> = db.customers.iter().filter(|c| c.name == r).collect();
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    if exact.len() > 1 {
        return Err(EvoError::Conflict(format!(
            "multiple customers are named '{r}', use the customer id instead"
        )));
    }
    let needle = r.to_lowercase();
    let ci: Vec<&Customer> = db
        .customers
        .iter()
        .filter(|c| c.name.to_lowercase() == needle)
        .collect();
    if ci.len() == 1 {
        return Ok(ci[0]);
    }
    if ci.len() > 1 {
        return Err(EvoError::Conflict(format!(
            "multiple customers match '{r}', use the customer id instead"
        )));
    }
    Err(EvoError::NotFound(format!("customer '{r}'")))
}

/// Resolve an item by SKU (case-insensitive).
pub fn find_item<'a>(db: &'a Database, sku: &str) -> Result<&'a Item> {
    let sku = sku.trim();
    if sku.is_empty() {
        return Err(EvoError::Validation("item sku is required".into()));
    }
    db.items
        .iter()
        .find(|i| i.sku.eq_ignore_ascii_case(sku))
        .ok_or_else(|| EvoError::NotFound(format!("item sku '{sku}'")))
}

/// The first warehouse is the default one; it is created on demand.
pub fn default_warehouse(db: &mut Database) -> Result<Warehouse> {
    if let Some(w) = db.warehouses.first() {
        return Ok(w.clone());
    }
    let id = db.alloc_warehouse_id()?;
    let warehouse = Warehouse {
        id,
        name: "主仓库".to_string(),
        created_at: now_rfc3339(),
    };
    db.warehouses.push(warehouse.clone());
    Ok(warehouse)
}

/// Resolve an optional warehouse reference; `None` means the default warehouse.
pub fn resolve_warehouse(db: &mut Database, reference: Option<&str>) -> Result<Warehouse> {
    match reference.map(str::trim).filter(|r| !r.is_empty()) {
        None => default_warehouse(db),
        Some(r) => {
            if let Some(w) = db.warehouses.iter().find(|w| w.id.eq_ignore_ascii_case(r)) {
                return Ok(w.clone());
            }
            if let Some(w) = db.warehouses.iter().find(|w| w.name == r) {
                return Ok(w.clone());
            }
            Err(EvoError::NotFound(format!("warehouse '{r}'")))
        }
    }
}

// ---------------------------------------------------------------------------
// Stock
// ---------------------------------------------------------------------------

/// On-hand quantity. `warehouse_id = None` sums every warehouse.
pub fn stock_on_hand(db: &Database, sku: &str, warehouse_id: Option<&str>) -> f64 {
    db.stock_moves
        .iter()
        .filter(|m| m.sku.eq_ignore_ascii_case(sku))
        .filter(|m| match warehouse_id {
            Some(w) => m.warehouse_id.eq_ignore_ascii_case(w),
            None => true,
        })
        .map(|m| match m.direction {
            MoveDirection::In => m.qty,
            MoveDirection::Out => -m.qty,
        })
        .sum()
}

pub fn stock_in(
    db: &mut Database,
    sku: &str,
    warehouse: Option<&str>,
    qty: f64,
    reference: &str,
) -> Result<StockMove> {
    validate_qty(qty)?;
    let canonical_sku = find_item(db, sku)?.sku.clone();
    let wh = resolve_warehouse(db, warehouse)?;
    let current = stock_on_hand(db, &canonical_sku, Some(&wh.id));
    if !current.is_finite() || !(current + qty).is_finite() {
        return Err(EvoError::Validation(format!(
            "stock on hand for SKU '{}' in warehouse '{}' would become non-finite",
            canonical_sku, wh.id
        )));
    }
    let id = db.alloc_stock_move_id()?;
    let mv = StockMove {
        id,
        sku: canonical_sku,
        warehouse_id: wh.id,
        qty,
        direction: MoveDirection::In,
        reference: reference.trim().to_string(),
        at: now_rfc3339(),
    };
    db.stock_moves.push(mv.clone());
    Ok(mv)
}

pub fn stock_out(
    db: &mut Database,
    sku: &str,
    warehouse: Option<&str>,
    qty: f64,
    reference: &str,
) -> Result<StockMove> {
    validate_qty(qty)?;
    let canonical_sku = find_item(db, sku)?.sku.clone();
    let wh = resolve_warehouse(db, warehouse)?;
    let available = stock_on_hand(db, &canonical_sku, Some(&wh.id));
    if !available.is_finite() {
        return Err(EvoError::Validation(format!(
            "stock on hand for SKU '{}' in warehouse '{}' is not finite",
            canonical_sku, wh.id
        )));
    }
    if available + EPS < qty {
        return Err(EvoError::InsufficientStock {
            sku: canonical_sku,
            requested: qty,
            available,
        });
    }
    let id = db.alloc_stock_move_id()?;
    let mv = StockMove {
        id,
        sku: canonical_sku,
        warehouse_id: wh.id,
        qty,
        direction: MoveDirection::Out,
        reference: reference.trim().to_string(),
        at: now_rfc3339(),
    };
    db.stock_moves.push(mv.clone());
    Ok(mv)
}

/// Derived stock levels: one row per item x warehouse.
///
/// Aggregates moves once in O(moves), then emits item x warehouse rows in
/// O(items * warehouses). The old implementation rescanned every move for
/// every pair, which became quadratic on large inventories.
pub fn stock_levels(db: &Database) -> Vec<StockLevel> {
    let mut totals: HashMap<String, HashMap<String, f64>> =
        HashMap::with_capacity(db.stock_moves.len());
    for m in &db.stock_moves {
        let delta = match m.direction {
            MoveDirection::In => m.qty,
            MoveDirection::Out => -m.qty,
        };
        *totals
            .entry(m.sku.to_lowercase())
            .or_default()
            .entry(m.warehouse_id.to_lowercase())
            .or_insert(0.0) += delta;
    }
    let wh_keys: Vec<String> = db.warehouses.iter().map(|w| w.id.to_lowercase()).collect();
    let mut out = Vec::with_capacity(db.items.len().saturating_mul(db.warehouses.len()));
    for item in &db.items {
        let sku_key = item.sku.to_lowercase();
        let per_warehouse = totals.get(&sku_key);
        for (idx, wh) in db.warehouses.iter().enumerate() {
            let on_hand = per_warehouse
                .and_then(|m| m.get(&wh_keys[idx]))
                .copied()
                .unwrap_or(0.0);
            out.push(StockLevel {
                sku: item.sku.clone(),
                name: item.name.clone(),
                uom: item.uom.clone(),
                warehouse_id: wh.id.clone(),
                on_hand,
                reorder_point: item.reorder_point,
                below_reorder_point: item.reorder_point > 0.0 && on_hand < item.reorder_point,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Sales orders
// ---------------------------------------------------------------------------

/// A line given to `create_sales_order`: `(sku, qty, optional unit_price)`.
pub type OrderLineInput = (String, f64, Option<f64>);

pub fn create_sales_order(
    db: &mut Database,
    customer_ref: &str,
    lines: &[OrderLineInput],
    notes: &str,
) -> Result<SalesOrder> {
    if lines.is_empty() {
        return Err(EvoError::Validation(
            "an order needs at least one line".into(),
        ));
    }
    let customer_id = resolve_customer(db, customer_ref)?.id.clone();

    let (order_lines, total) = {
        // Match `find_item`/stock lookups: the first item winning a
        // case-insensitive SKU is canonical. Collecting into a HashMap let a
        // later duplicate override it and silently use a different price.
        let mut item_index: HashMap<String, &Item> = HashMap::new();
        for item in &db.items {
            item_index
                .entry(item.sku.to_lowercase())
                .or_insert(item);
        }
        let mut order_lines = Vec::with_capacity(lines.len());
        let mut total = 0.0_f64;
        for (sku, qty, unit_price) in lines {
            validate_qty(*qty)?;
            let trimmed = sku.trim();
            if trimmed.is_empty() {
                return Err(EvoError::Validation("item sku is required".into()));
            }
            let item = item_index
                .get(&trimmed.to_lowercase())
                .copied()
                .ok_or_else(|| EvoError::NotFound(format!("item sku '{trimmed}'")))?;
            let price = unit_price.unwrap_or(item.unit_price);
            if !price.is_finite() || price < 0.0 {
                return Err(EvoError::Validation(format!(
                    "unit_price for {} must be a finite number >= 0",
                    item.sku
                )));
            }
            let raw_amount = qty * price;
            if !raw_amount.is_finite() {
                return Err(EvoError::Validation(format!(
                    "line amount for {} is not finite (qty * unit_price overflow)",
                    item.sku
                )));
            }
            let amount = round2(raw_amount);
            if !amount.is_finite() {
                return Err(EvoError::Validation(format!(
                    "line amount for {} overflows while rounding",
                    item.sku
                )));
            }
            total += amount;
            if !total.is_finite() {
                return Err(EvoError::Validation(
                    "sales order total is not finite (amount overflow)".into(),
                ));
            }
            order_lines.push(OrderLine {
                sku: item.sku.clone(),
                qty: *qty,
                unit_price: price,
                amount,
            });
        }
        (order_lines, total)
    };

    let total = round2(total);
    if !total.is_finite() {
        return Err(EvoError::Validation(
            "sales order total overflows while rounding".into(),
        ));
    }
    let id = db.alloc_sales_order_id()?;
    let order = SalesOrder {
        id,
        customer_id,
        status: OrderStatus::Draft,
        lines: order_lines,
        total,
        notes: notes.trim().to_string(),
        created_at: now_rfc3339(),
        confirmed_at: None,
        fulfilled_at: None,
        cancelled_at: None,
    };
    db.sales_orders.push(order.clone());
    Ok(order)
}

fn find_order_index(db: &Database, id: &str) -> Result<usize> {
    let needle = id.trim();
    if needle.is_empty() {
        return Err(EvoError::Validation("order id is required".into()));
    }
    if let Some(i) = db
        .sales_orders
        .iter()
        .position(|o| o.id.eq_ignore_ascii_case(needle))
    {
        return Ok(i);
    }
    if let Ok(n) = needle.parse::<u64>() {
        let candidate = format!("SO-{n:04}");
        if let Some(i) = db
            .sales_orders
            .iter()
            .position(|o| o.id.eq_ignore_ascii_case(&candidate))
        {
            return Ok(i);
        }
    }
    Err(EvoError::NotFound(format!("sales order '{needle}'")))
}

pub fn confirm_sales_order(db: &mut Database, id: &str) -> Result<SalesOrder> {
    let idx = find_order_index(db, id)?;
    let order = &db.sales_orders[idx];
    if order.status != OrderStatus::Draft {
        return Err(EvoError::Conflict(format!(
            "order {} is {}, only a draft order can be confirmed",
            order.id,
            order.status.as_str()
        )));
    }

    // Credit check: a credit_limit of 0 means "not configured".
    let customer_id = order.customer_id.clone();
    let order_total = order.total;
    if !order_total.is_finite() || order_total < 0.0 {
        return Err(EvoError::Validation(format!(
            "order {} total must be a finite number >= 0 (got {order_total})",
            order.id
        )));
    }
    let Some(customer) = db.customers.iter().find(|c| c.id == customer_id) else {
        return Err(EvoError::Validation(format!(
            "order {} references missing customer '{customer_id}'",
            order.id
        )));
    };
    if !customer.credit_limit.is_finite() || customer.credit_limit < 0.0 {
        return Err(EvoError::Validation(format!(
            "customer {} credit_limit must be a finite number >= 0 (got {})",
            customer.name, customer.credit_limit
        )));
    }
    if customer.credit_limit > 0.0 {
        let outstanding: f64 = db
            .sales_orders
            .iter()
            .filter(|o| o.customer_id == customer_id && o.status == OrderStatus::Confirmed)
            .map(|o| o.total)
            .sum();
        if !outstanding.is_finite() {
            return Err(EvoError::Validation(format!(
                "outstanding balance for customer {} is not finite",
                customer.name
            )));
        }
        if outstanding + order_total > customer.credit_limit + EPS {
            return Err(EvoError::Validation(format!(
                "credit limit exceeded for customer {}: limit {:.2}, outstanding {:.2}, order {:.2}",
                customer.name, customer.credit_limit, outstanding, order_total
            )));
        }
    }

    let o = &mut db.sales_orders[idx];
    o.status = OrderStatus::Confirmed;
    o.confirmed_at = Some(now_rfc3339());
    Ok(o.clone())
}

pub fn fulfill_sales_order(db: &mut Database, id: &str) -> Result<SalesOrder> {
    let idx = find_order_index(db, id)?;
    let status = db.sales_orders[idx].status;
    if status != OrderStatus::Confirmed {
        return Err(EvoError::Conflict(format!(
            "order {} is {}, only a confirmed order can be fulfilled",
            db.sales_orders[idx].id,
            status.as_str()
        )));
    }

    let order_id = db.sales_orders[idx].id.clone();
    let lines = db.sales_orders[idx].lines.clone();
    for line in &lines {
        validate_qty(line.qty).map_err(|_| {
            EvoError::Validation(format!(
                "sales order {order_id} has invalid quantity {} for SKU '{}'",
                line.qty, line.sku
            ))
        })?;
    }

    // Aggregate demand per SKU case-insensitively (stock lookups and SKU
    // uniqueness are case-insensitive). Two lines such as `SKU-001` and
    // `sku-001` must compete for the same stock instead of each passing
    // individually and overdrawing the ledger.
    let need = {
        let mut need: Vec<(String, f64)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for line in &lines {
            let key = line.sku.to_lowercase();
            if let Some(&i) = index.get(&key) {
                need[i].1 += line.qty;
            } else {
                index.insert(key, need.len());
                need.push((line.sku.clone(), line.qty));
            }
        }
        need
    };
    for (sku, qty) in &need {
        if !qty.is_finite() {
            return Err(EvoError::Validation(format!(
                "sales order {order_id} demand for SKU '{sku}' overflows"
            )));
        }
    }

    let wh = default_warehouse(db)?;
    let available_by_sku: HashMap<String, f64> = {
        let mut totals: HashMap<String, f64> = HashMap::new();
        for m in &db.stock_moves {
            if !m.warehouse_id.eq_ignore_ascii_case(&wh.id) {
                continue;
            }
            let delta = match m.direction {
                MoveDirection::In => m.qty,
                MoveDirection::Out => -m.qty,
            };
            *totals.entry(m.sku.to_lowercase()).or_insert(0.0) += delta;
        }
        totals
    };
    for (sku, qty) in &need {
        let available = available_by_sku
            .get(&sku.to_lowercase())
            .copied()
            .unwrap_or(0.0);
        if !available.is_finite() {
            return Err(EvoError::Validation(format!(
                "stock on hand for SKU '{sku}' in warehouse '{}' is not finite",
                wh.id
            )));
        }
        if available + EPS < *qty {
            return Err(EvoError::InsufficientStock {
                sku: sku.clone(),
                requested: *qty,
                available,
            });
        }
    }

    // Reserve every move id before writing any stock move so an exhausted
    // sequence cannot leave a half-fulfilled order with partial stock moves.
    let mut move_ids = Vec::with_capacity(need.len());
    for _ in &need {
        move_ids.push(db.alloc_stock_move_id()?);
    }
    for ((sku, qty), move_id) in need.iter().zip(move_ids) {
        db.stock_moves.push(StockMove {
            id: move_id,
            sku: sku.clone(),
            warehouse_id: wh.id.clone(),
            qty: *qty,
            direction: MoveDirection::Out,
            reference: order_id.clone(),
            at: now_rfc3339(),
        });
    }

    let o = &mut db.sales_orders[idx];
    o.status = OrderStatus::Fulfilled;
    o.fulfilled_at = Some(now_rfc3339());
    Ok(o.clone())
}

pub fn cancel_sales_order(db: &mut Database, id: &str) -> Result<SalesOrder> {
    let idx = find_order_index(db, id)?;
    let status = db.sales_orders[idx].status;
    match status {
        OrderStatus::Draft | OrderStatus::Confirmed => {}
        _ => {
            return Err(EvoError::Conflict(format!(
                "order {} is {}, only draft or confirmed orders can be cancelled",
                db.sales_orders[idx].id,
                status.as_str()
            )));
        }
    }
    let o = &mut db.sales_orders[idx];
    o.status = OrderStatus::Cancelled;
    o.cancelled_at = Some(now_rfc3339());
    Ok(o.clone())
}

// ---------------------------------------------------------------------------
// Reporting
// ---------------------------------------------------------------------------

pub fn business_summary(db: &Database) -> serde_json::Value {
    let (mut draft, mut confirmed, mut fulfilled, mut cancelled) = (0usize, 0, 0, 0);
    for o in &db.sales_orders {
        match o.status {
            OrderStatus::Draft => draft += 1,
            OrderStatus::Confirmed => confirmed += 1,
            OrderStatus::Fulfilled => fulfilled += 1,
            OrderStatus::Cancelled => cancelled += 1,
        }
    }
    let open_value: f64 = db
        .sales_orders
        .iter()
        .filter(|o| matches!(o.status, OrderStatus::Draft | OrderStatus::Confirmed))
        .map(|o| o.total)
        .sum::<f64>()
        + 0.0; // normalise an empty sum (-0.0) to 0.0
    let low_stock = stock_levels(db)
        .into_iter()
        .filter(|s| s.below_reorder_point)
        .count();

    json!({
        "customers": db.customers.len(),
        "suppliers": db.suppliers.len(),
        "items": db.items.len(),
        "warehouses": db.warehouses.len(),
        "stock_moves": db.stock_moves.len(),
        "sales_orders": {
            "total": db.sales_orders.len(),
            "draft": draft,
            "confirmed": confirmed,
            "fulfilled": fulfilled,
            "cancelled": cancelled
        },
        "open_order_value": round2(open_value),
        "below_reorder_point": low_stock
    })
}

/// Aggregated business report: sales performance by customer and item plus
/// inventory valuation. Read-only and deterministic for a given database.
pub fn business_report(db: &Database) -> serde_json::Value {
    let (mut draft, mut confirmed, mut fulfilled, mut cancelled) = (0usize, 0, 0, 0);
    let (mut fulfilled_revenue, mut open_order_value) = (0.0f64, 0.0f64);
    let customer_names: HashMap<&str, &str> = db
        .customers
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    // SKUs are case-insensitive everywhere else (lookup, stock, order
    // creation). Index the report map the same way so imported or hand-edited
    // orders whose line SKU differs only by case still resolve the item name
    // and inventory value.
    let mut items_by_sku: HashMap<String, &Item> = HashMap::new();
    for item in &db.items {
        items_by_sku
            .entry(item.sku.to_lowercase())
            .or_insert(item);
    }

    // (name, orders, fulfilled_revenue, open_order_value)
    let mut by_customer: BTreeMap<String, (String, usize, f64, f64)> = BTreeMap::new();
    // (qty_sold, revenue)
    let mut by_item: BTreeMap<String, (f64, f64)> = BTreeMap::new();

    for o in &db.sales_orders {
        match o.status {
            OrderStatus::Draft => {
                draft += 1;
                open_order_value += o.total;
            }
            OrderStatus::Confirmed => {
                confirmed += 1;
                open_order_value += o.total;
            }
            OrderStatus::Fulfilled => {
                fulfilled += 1;
                fulfilled_revenue += o.total;
                for line in &o.lines {
                    let e = by_item.entry(line.sku.clone()).or_insert((0.0, 0.0));
                    e.0 += line.qty;
                    e.1 += line.amount;
                }
            }
            OrderStatus::Cancelled => cancelled += 1,
        }
        if o.status != OrderStatus::Cancelled {
            let name = customer_names
                .get(o.customer_id.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| o.customer_id.clone());
            let e = by_customer
                .entry(o.customer_id.clone())
                .or_insert((name, 0, 0.0, 0.0));
            e.1 += 1;
            match o.status {
                OrderStatus::Fulfilled => e.2 += o.total,
                OrderStatus::Draft | OrderStatus::Confirmed => e.3 += o.total,
                OrderStatus::Cancelled => {}
            }
        }
    }

    // Sort typed tuples before building JSON: the old code indexed
    // serde_json::Value in every comparator call, which was slow for large
    // reports and did unnecessary Value lookups.
    let mut customer_rows: Vec<(String, String, usize, f64, f64)> = by_customer
        .into_iter()
        .map(|(id, (name, orders, revenue, open))| (id, name, orders, revenue, open))
        .collect();
    customer_rows.sort_by(|a, b| {
        b.3.total_cmp(&a.3)
            .then_with(|| b.4.total_cmp(&a.4))
            .then_with(|| a.0.cmp(&b.0))
    });
    let customers: Vec<serde_json::Value> = customer_rows
        .into_iter()
        .map(|(id, name, orders, revenue, open)| {
            json!({
                "customer_id": id,
                "name": name,
                "orders": orders,
                "fulfilled_revenue": round2(revenue),
                "open_order_value": round2(open)
            })
        })
        .collect();

    let mut item_rows: Vec<(String, &str, f64, f64)> = by_item
        .into_iter()
        .map(|(sku, (qty, revenue))| {
            let name = items_by_sku
                .get(&sku.to_lowercase())
                .map(|i| i.name.as_str())
                .unwrap_or("");
            (sku, name, qty, revenue)
        })
        .collect();
    item_rows.sort_by(|a, b| b.3.total_cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
    let items: Vec<serde_json::Value> = item_rows
        .into_iter()
        .map(|(sku, name, qty, revenue)| {
            json!({
                "sku": sku,
                "name": name,
                "qty_sold": round2(qty),
                "revenue": round2(revenue)
            })
        })
        .collect();

    let levels = stock_levels(db);
    let mut total_on_hand = 0.0f64;
    let mut inventory_value = 0.0f64;
    let mut low_stock = Vec::new();
    for l in &levels {
        total_on_hand += l.on_hand;
        if let Some(item) = items_by_sku.get(&l.sku.to_lowercase()) {
            inventory_value += l.on_hand * item.unit_price;
        }
        if l.below_reorder_point {
            low_stock.push(json!({
                "sku": l.sku,
                "name": l.name,
                "warehouse_id": l.warehouse_id,
                "on_hand": l.on_hand,
                "reorder_point": l.reorder_point
            }));
        }
    }

    json!({
        "sales": {
            "orders": {
                "total": db.sales_orders.len(),
                "draft": draft,
                "confirmed": confirmed,
                "fulfilled": fulfilled,
                "cancelled": cancelled
            },
            "fulfilled_revenue": round2(fulfilled_revenue),
            "open_order_value": round2(open_order_value),
            "average_fulfilled_order": if fulfilled > 0 { round2(fulfilled_revenue / fulfilled as f64) } else { 0.0 }
        },
        "by_customer": customers,
        "by_item": items,
        "inventory": {
            "total_on_hand": round2(total_on_hand),
            "inventory_value": round2(inventory_value),
            "below_reorder_point": low_stock.len(),
            "low_stock": low_stock
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> Database {
        let mut db = Database::default();
        create_customer(&mut db, "张三", "13800000000", "", "", 1000.0).unwrap();
        create_item(&mut db, "SKU-001", "螺丝 M6", "pcs", 2.5, 5.0).unwrap();
        create_item(&mut db, "SKU-002", "钢板", "kg", 10.0, 0.0).unwrap();
        db
    }

    #[test]
    fn customer_and_item_creation() {
        let mut db = Database::default();
        let c = create_customer(&mut db, " Acme ", "", "", "", 0.0).unwrap();
        assert_eq!(c.id, "CUST-0001");
        assert_eq!(c.name, "Acme");

        let i = create_item(&mut db, "abc-1", "Widget", "", 1.0, 0.0).unwrap();
        assert_eq!(i.id, "ITEM-0001");
        assert_eq!(i.uom, "pcs");
        assert!(create_item(&mut db, "ABC-1", "Dup", "", 1.0, 0.0).is_err());
    }

    #[test]
    fn stock_in_out_and_levels() {
        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, 20.0, "PO-1").unwrap();
        assert_eq!(stock_on_hand(&db, "SKU-001", None), 20.0);
        stock_out(&mut db, "SKU-001", None, 6.0, "adj").unwrap();
        assert_eq!(stock_on_hand(&db, "SKU-001", None), 14.0);
        let lv = stock_levels(&db);
        let row = lv.iter().find(|l| l.sku == "SKU-001").unwrap();
        assert_eq!(row.on_hand, 14.0);
        assert!(!row.below_reorder_point);
    }

    #[test]
    fn order_lifecycle_deducts_stock() {
        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, 10.0, "PO-1").unwrap();
        let order = create_sales_order(
            &mut db,
            "张三",
            &[("SKU-001".to_string(), 4.0, None)],
            "test",
        )
        .unwrap();
        assert_eq!(order.total, 10.0);
        assert_eq!(order.status, OrderStatus::Draft);

        confirm_sales_order(&mut db, &order.id).unwrap();
        let done = fulfill_sales_order(&mut db, &order.id).unwrap();
        assert_eq!(done.status, OrderStatus::Fulfilled);
        assert_eq!(stock_on_hand(&db, "SKU-001", None), 6.0);
    }

    #[test]
    fn insufficient_stock_is_rejected() {
        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, 2.0, "PO-1").unwrap();
        let order =
            create_sales_order(&mut db, "张三", &[("SKU-001".to_string(), 5.0, None)], "").unwrap();
        confirm_sales_order(&mut db, &order.id).unwrap();
        let err = fulfill_sales_order(&mut db, &order.id).unwrap_err();
        assert!(matches!(err, EvoError::InsufficientStock { .. }));
        // Order stays confirmed, stock untouched.
        assert_eq!(db.sales_orders[0].status, OrderStatus::Confirmed);
        assert_eq!(stock_on_hand(&db, "SKU-001", None), 2.0);
    }

    #[test]
    fn fulfill_aggregates_case_variant_skus_and_rejects_nonpositive_lines() {
        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, 5.0, "PO-1").unwrap();
        let order = create_sales_order(
            &mut db,
            "张三",
            &[("SKU-001".to_string(), 3.0, None)],
            "test",
        )
        .unwrap();
        confirm_sales_order(&mut db, &order.id).unwrap();
        let mut variant = db.sales_orders[0].lines[0].clone();
        variant.sku = "sku-001".into();
        db.sales_orders[0].lines.push(variant);

        let err = fulfill_sales_order(&mut db, &order.id).unwrap_err();
        match err {
            EvoError::InsufficientStock {
                requested,
                available,
                ..
            } => {
                assert!((requested - 6.0).abs() < EPS, "requested={requested}");
                assert!((available - 5.0).abs() < EPS, "available={available}");
            }
            other => panic!("expected InsufficientStock, got {other:?}"),
        }
        assert_eq!(db.sales_orders[0].status, OrderStatus::Confirmed);
        assert_eq!(stock_on_hand(&db, "SKU-001", None), 5.0);

        stock_in(&mut db, "SKU-001", None, 10.0, "PO-2").unwrap();
        db.sales_orders[0].lines = vec![db.sales_orders[0].lines[0].clone()];
        db.sales_orders[0].lines[0].qty = -2.0;
        let err = fulfill_sales_order(&mut db, &order.id).unwrap_err();
        assert!(matches!(err, EvoError::Validation(_)), "{err:?}");
        assert_eq!(db.sales_orders[0].status, OrderStatus::Confirmed);
        assert_eq!(stock_on_hand(&db, "SKU-001", None), 15.0);
    }

    #[test]
    fn credit_limit_is_enforced() {
        let mut db = seeded();
        let o1 = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-001".to_string(), 60.0, Some(10.0))],
            "",
        )
        .unwrap();
        confirm_sales_order(&mut db, &o1.id).unwrap();

        let o2 = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-001".to_string(), 50.0, Some(10.0))],
            "",
        )
        .unwrap();
        // outstanding 600 + 500 > credit limit 1000
        assert!(confirm_sales_order(&mut db, &o2.id).is_err());
    }

    #[test]
    fn overflowing_line_amount_is_rejected() {
        let mut db = seeded();
        // Finite qty and price individually, but the product overflows f64.
        let err = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-001".to_string(), 1e308, Some(1e308))],
            "",
        )
        .unwrap_err();
        assert!(err.to_string().contains("not finite"), "{err}");
        assert!(db.sales_orders.is_empty());

        // A large but finite product can still overflow inside round2(x) (x * 100).
        let err = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-001".to_string(), 1.0, Some(1e307))],
            "",
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("overflows while rounding"),
            "{err}"
        );
        assert!(db.sales_orders.is_empty());
    }

    #[test]
    fn overflowing_order_total_during_rounding_is_rejected() {
        let mut db = seeded();
        // Each line survives round2(), and their sum is still finite, but
        // rounding the order total multiplies it by 100 and overflows f64.
        let err = create_sales_order(
            &mut db,
            "CUST-0001",
            &[
                ("SKU-001".to_string(), 1.0, Some(1e306)),
                ("SKU-002".to_string(), 1.0, Some(1e306)),
            ],
            "",
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("total overflows while rounding"),
            "{err}"
        );
        assert!(db.sales_orders.is_empty());
    }

    #[test]
    fn confirm_rejects_missing_customer_and_invalid_total() {
        let mut db = seeded();
        let mut dangling = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-002".to_string(), 1.0, None)],
            "",
        )
        .unwrap();
        dangling.customer_id = "CUST-9999".into();
        let idx = db
            .sales_orders
            .iter()
            .position(|o| o.id == dangling.id)
            .unwrap();
        db.sales_orders[idx].customer_id = "CUST-9999".into();
        let err = confirm_sales_order(&mut db, &dangling.id).unwrap_err();
        assert!(err.to_string().contains("missing customer"), "{err}");
        assert_eq!(db.sales_orders[idx].status, OrderStatus::Draft);

        let mut bad_total = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-002".to_string(), 1.0, None)],
            "",
        )
        .unwrap();
        let idx2 = db
            .sales_orders
            .iter()
            .position(|o| o.id == bad_total.id)
            .unwrap();
        db.sales_orders[idx2].total = f64::NAN;
        bad_total.total = f64::NAN;
        let err = confirm_sales_order(&mut db, &bad_total.id).unwrap_err();
        assert!(err.to_string().contains("total must be a finite"), "{err}");
        assert_eq!(db.sales_orders[idx2].status, OrderStatus::Draft);
    }

    #[test]
    fn non_finite_inventory_and_demand_are_rejected() {
        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, f64::MAX, "PO-1").unwrap();
        let moves_before = db.stock_moves.len();
        let err = stock_in(&mut db, "SKU-001", None, f64::MAX, "PO-2").unwrap_err();
        assert!(
            err.to_string().contains("would become non-finite"),
            "{err}"
        );
        assert_eq!(db.stock_moves.len(), moves_before);
        assert!(stock_on_hand(&db, "SKU-001", None).is_finite());

        // A legacy or corrupted ledger may already contain overflowing totals;
        // stock_out must not treat infinity as available stock.
        let wh = default_warehouse(&mut db).unwrap();
        let corrupt_id = db.alloc_stock_move_id().unwrap();
        db.stock_moves.push(StockMove {
            id: corrupt_id,
            sku: "SKU-001".into(),
            warehouse_id: wh.id.clone(),
            qty: f64::MAX,
            direction: MoveDirection::In,
            reference: "corrupt".into(),
            at: now_rfc3339(),
        });
        assert!(stock_on_hand(&db, "SKU-001", None).is_infinite());
        let err = stock_out(&mut db, "SKU-001", None, 1.0, "adj").unwrap_err();
        assert!(matches!(err, EvoError::Validation(_)), "{err:?}");
        assert_eq!(db.stock_moves.len(), moves_before + 1);

        // Two finite order lines whose aggregate demand overflows must fail
        // before any outbound move is written.
        let mut demand_db = seeded();
        stock_in(&mut demand_db, "SKU-001", None, f64::MAX, "PO-1").unwrap();
        let order = create_sales_order(
            &mut demand_db,
            "CUST-0001",
            &[
                ("SKU-001".to_string(), f64::MAX, Some(0.0)),
                ("SKU-001".to_string(), f64::MAX, Some(0.0)),
            ],
            "",
        )
        .unwrap();
        confirm_sales_order(&mut demand_db, &order.id).unwrap();
        let err = fulfill_sales_order(&mut demand_db, &order.id).unwrap_err();
        assert!(err.to_string().contains("demand for SKU 'SKU-001' overflows"), "{err}");
        assert_eq!(demand_db.sales_orders[0].status, OrderStatus::Confirmed);
        assert_eq!(demand_db.stock_moves.len(), 1);

        // Existing overflowed stock must also block fulfillment.
        let mut stock_db = seeded();
        stock_in(&mut stock_db, "SKU-001", None, f64::MAX, "PO-1").unwrap();
        let wh = default_warehouse(&mut stock_db).unwrap();
        let corrupt_id = stock_db.alloc_stock_move_id().unwrap();
        stock_db.stock_moves.push(StockMove {
            id: corrupt_id,
            sku: "SKU-001".into(),
            warehouse_id: wh.id,
            qty: f64::MAX,
            direction: MoveDirection::In,
            reference: "corrupt".into(),
            at: now_rfc3339(),
        });
        let order = create_sales_order(
            &mut stock_db,
            "CUST-0001",
            &[("SKU-001".to_string(), 1.0, Some(0.0))],
            "",
        )
        .unwrap();
        confirm_sales_order(&mut stock_db, &order.id).unwrap();
        let err = fulfill_sales_order(&mut stock_db, &order.id).unwrap_err();
        assert!(err.to_string().contains("is not finite"), "{err}");
        assert_eq!(stock_db.sales_orders[0].status, OrderStatus::Confirmed);
        assert_eq!(stock_db.stock_moves.len(), 2);
    }

    #[test]
    fn exhausted_id_sequences_fail_without_corrupting_state() {
        let mut db = seeded();
        db.seq.customer = u64::MAX;
        let customers = db.customers.len();
        let err = create_customer(&mut db, "Overflow", "", "", "", 0.0).unwrap_err();
        assert!(matches!(err, EvoError::Conflict(ref m) if m.contains("exhausted")), "{err:?}");
        assert_eq!(db.customers.len(), customers);
        assert_eq!(db.seq.customer, u64::MAX);

        let mut db = seeded();
        db.customers.push(Customer {
            id: "CUST-18446744073709551615".into(),
            name: "Imported".into(),
            contact: String::new(),
            email: String::new(),
            phone: String::new(),
            credit_limit: 0.0,
            created_at: now_rfc3339(),
        });
        db.reconcile_seq();
        assert_eq!(db.seq.customer, u64::MAX);
        assert!(create_customer(&mut db, "AfterImport", "", "", "", 0.0).is_err());

        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, 5.0, "PO-1").unwrap();
        stock_in(&mut db, "SKU-002", None, 5.0, "PO-2").unwrap();
        let order = create_sales_order(
            &mut db,
            "CUST-0001",
            &[
                ("SKU-001".to_string(), 1.0, None),
                ("SKU-002".to_string(), 1.0, None),
            ],
            "",
        )
        .unwrap();
        confirm_sales_order(&mut db, &order.id).unwrap();
        let moves_before = db.stock_moves.len();
        db.seq.stock_move = u64::MAX - 1;
        let err = fulfill_sales_order(&mut db, &order.id).unwrap_err();
        assert!(matches!(err, EvoError::Conflict(ref m) if m.contains("exhausted")), "{err:?}");
        assert_eq!(db.stock_moves.len(), moves_before, "no partial stock move may be written");
        assert_eq!(
            db.sales_orders.iter().find(|o| o.id == order.id).unwrap().status,
            OrderStatus::Confirmed
        );
    }

    #[test]
    fn confirm_rejects_invalid_customer_credit_limit() {
        for bad in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut db = seeded();
            let order = create_sales_order(
                &mut db,
                "CUST-0001",
                &[("SKU-002".to_string(), 1.0, None)],
                "",
            )
            .unwrap();
            db.customers[0].credit_limit = bad;
            let err = confirm_sales_order(&mut db, &order.id).unwrap_err();
            assert!(
                err.to_string().contains("credit_limit must be a finite"),
                "bad={bad}: {err}"
            );
            assert_eq!(db.sales_orders[0].status, OrderStatus::Draft);
        }
    }

    #[test]
    fn state_machine_conflicts() {
        let mut db = seeded();
        let o = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-002".to_string(), 1.0, None)],
            "",
        )
        .unwrap();
        assert!(fulfill_sales_order(&mut db, &o.id).is_err());
        cancel_sales_order(&mut db, &o.id).unwrap();
        assert!(confirm_sales_order(&mut db, &o.id).is_err());
        assert!(cancel_sales_order(&mut db, &o.id).is_err());
    }

    #[test]
    fn summary_counts() {
        let mut db = seeded();
        let o = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-002".to_string(), 2.0, None)],
            "",
        )
        .unwrap();
        confirm_sales_order(&mut db, &o.id).unwrap();
        let s = business_summary(&db);
        assert_eq!(s["sales_orders"]["confirmed"], 1);
        assert_eq!(s["open_order_value"], 20.0);
    }

    #[test]
    fn order_pricing_uses_first_case_insensitive_sku_like_lookup() {
        let mut db = seeded();
        // Simulate an imported database containing a duplicate SKU that
        // differs only by case (normal creation rejects this).
        let mut duplicate = db.items[0].clone();
        duplicate.id = "ITEM-9999".into();
        duplicate.sku = "sku-001".into();
        duplicate.name = "伪造的重复物料".into();
        duplicate.unit_price = 99.0;
        db.items.push(duplicate);

        assert_eq!(find_item(&db, "SKU-001").unwrap().unit_price, 2.5);
        let order = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-001".to_string(), 2.0, None)],
            "",
        )
        .unwrap();
        assert_eq!(order.lines[0].unit_price, 2.5);
        assert_eq!(order.total, 5.0);
    }

    #[test]
    fn business_report_resolves_case_variant_legacy_line_skus() {
        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, 8.0, "PO-1").unwrap();
        let order = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-001".to_string(), 4.0, None)],
            "",
        )
        .unwrap();
        confirm_sales_order(&mut db, &order.id).unwrap();
        fulfill_sales_order(&mut db, &order.id).unwrap();
        // Simulate an imported/hand-edited database where the order line kept
        // a different SKU casing than the item master row.
        let idx = db.sales_orders.iter().position(|o| o.id == order.id).unwrap();
        db.sales_orders[idx].lines[0].sku = "sku-001".to_string();

        let report = business_report(&db);
        assert_eq!(report["by_item"][0]["sku"], "sku-001");
        assert_eq!(report["by_item"][0]["name"], "螺丝 M6");
        assert_eq!(report["inventory"]["inventory_value"], 10.0);
    }

    #[test]
    fn business_report_aggregates_sales_and_inventory() {
        let mut db = seeded();
        stock_in(&mut db, "SKU-001", None, 8.0, "PO-1").unwrap();
        let o1 = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-001".to_string(), 4.0, None)],
            "",
        )
        .unwrap();
        confirm_sales_order(&mut db, &o1.id).unwrap();
        fulfill_sales_order(&mut db, &o1.id).unwrap();
        let _o2 = create_sales_order(
            &mut db,
            "CUST-0001",
            &[("SKU-002".to_string(), 2.0, None)],
            "",
        )
        .unwrap();

        let r = business_report(&db);
        assert_eq!(r["sales"]["orders"]["fulfilled"], 1);
        assert_eq!(r["sales"]["orders"]["draft"], 1);
        assert_eq!(r["sales"]["fulfilled_revenue"], 10.0);
        assert_eq!(r["sales"]["open_order_value"], 20.0);
        assert_eq!(r["sales"]["average_fulfilled_order"], 10.0);
        assert_eq!(r["by_item"][0]["sku"], "SKU-001");
        assert_eq!(r["by_item"][0]["qty_sold"], 4.0);
        assert_eq!(r["by_item"][0]["revenue"], 10.0);
        assert_eq!(r["by_customer"][0]["name"], "张三");
        assert_eq!(r["by_customer"][0]["fulfilled_revenue"], 10.0);
        assert_eq!(r["by_customer"][0]["open_order_value"], 20.0);
        assert_eq!(r["inventory"]["total_on_hand"], 4.0);
        assert_eq!(r["inventory"]["inventory_value"], 10.0);
        assert_eq!(r["inventory"]["below_reorder_point"], 1);
    }
}
