//! Action plans: the machine-readable bridge between natural language and the
//! ERP business rules ("AI 业务编排层" contract).
//!
//! A [`Plan`] is a JSON document `{ "title": "...", "actions": [ { "op": ..., "args": {...} } ] }`.
//! `execute_plan` runs every action in order and is all-or-nothing: on the
//! first failure nothing is written to the caller's `Database`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{EvoError, Result};
use crate::model::Database;
use crate::ops;

/// Description of one business operation, including a JSON Schema for its
/// arguments. Used by `list_operations`, by MCP tool definitions and by the
/// LLM system prompt.
#[derive(Debug, Clone, Serialize)]
pub struct OpSpec {
    pub name: &'static str,
    pub summary: &'static str,
    pub args: Value,
}

pub fn op_specs() -> Vec<OpSpec> {
    vec![
        OpSpec {
            name: "create_customer",
            summary: "Create a customer / 创建客户.",
            args: json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "Customer name"},
                    "contact": {"type": "string", "description": "Contact person"},
                    "email": {"type": "string"},
                    "phone": {"type": "string"},
                    "credit_limit": {"type": "number", "description": "Credit limit; 0 = not limited"}
                },
                "required": ["name"]
            }),
        },
        OpSpec {
            name: "create_supplier",
            summary: "Create a supplier / 创建供应商.",
            args: json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string"},
                    "contact": {"type": "string"},
                    "email": {"type": "string"},
                    "phone": {"type": "string"}
                },
                "required": ["name"]
            }),
        },
        OpSpec {
            name: "create_item",
            summary: "Create an item (material / product) with a unique SKU / 创建物料.",
            args: json!({
                "type": "object",
                "properties": {
                    "sku": {"type": "string", "description": "Unique SKU code"},
                    "name": {"type": "string"},
                    "uom": {"type": "string", "description": "Unit of measure, default pcs"},
                    "unit_price": {"type": "number", "description": "Default sales unit price, default 0"},
                    "reorder_point": {"type": "number", "description": "Low-stock warning threshold, default 0"}
                },
                "required": ["sku", "name"]
            }),
        },
        OpSpec {
            name: "create_warehouse",
            summary: "Create a warehouse / 创建仓库.",
            args: json!({
                "type": "object",
                "properties": {"name": {"type": "string"}},
                "required": ["name"]
            }),
        },
        OpSpec {
            name: "stock_in",
            summary: "Record stock coming in for a SKU / 入库.",
            args: json!({
                "type": "object",
                "properties": {
                    "sku": {"type": "string"},
                    "qty": {"type": "number", "description": "Quantity > 0"},
                    "warehouse": {"type": "string", "description": "Warehouse id or name; default warehouse when omitted"},
                    "reference": {"type": "string", "description": "Source document, e.g. PO-1"}
                },
                "required": ["sku", "qty"]
            }),
        },
        OpSpec {
            name: "stock_out",
            summary: "Record stock going out for a SKU / 出库. Fails when on-hand is insufficient.",
            args: json!({
                "type": "object",
                "properties": {
                    "sku": {"type": "string"},
                    "qty": {"type": "number", "description": "Quantity > 0"},
                    "warehouse": {"type": "string"},
                    "reference": {"type": "string"}
                },
                "required": ["sku", "qty"]
            }),
        },
        OpSpec {
            name: "create_sales_order",
            summary: "Create a draft sales order for a customer / 创建销售订单（草稿）.",
            args: json!({
                "type": "object",
                "properties": {
                    "customer": {"type": "string", "description": "Customer name or id (e.g. CUST-0001)"},
                    "lines": {
                        "type": "array",
                        "description": "Order lines",
                        "items": {
                            "type": "object",
                            "properties": {
                                "sku": {"type": "string"},
                                "qty": {"type": "number"},
                                "unit_price": {"type": "number", "description": "Defaults to the item unit_price"}
                            },
                            "required": ["sku", "qty"]
                        }
                    },
                    "notes": {"type": "string"}
                },
                "required": ["customer", "lines"]
            }),
        },
        OpSpec {
            name: "confirm_sales_order",
            summary: "Confirm a draft sales order (runs the credit-limit check) / 确认订单.",
            args: json!({
                "type": "object",
                "properties": {"order_id": {"type": "string", "description": "e.g. SO-0001"}},
                "required": ["order_id"]
            }),
        },
        OpSpec {
            name: "fulfill_sales_order",
            summary: "Fulfil a confirmed order: ship it and deduct stock / 发货出库.",
            args: json!({
                "type": "object",
                "properties": {"order_id": {"type": "string"}},
                "required": ["order_id"]
            }),
        },
        OpSpec {
            name: "cancel_sales_order",
            summary: "Cancel a draft or confirmed sales order / 取消订单.",
            args: json!({
                "type": "object",
                "properties": {"order_id": {"type": "string"}},
                "required": ["order_id"]
            }),
        },
    ]
}

/// One action inside a [`Plan`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanAction {
    pub op: String,
    #[serde(default)]
    pub args: Value,
}

/// A sequence of business actions, typically produced by an LLM planner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    #[serde(default)]
    pub title: String,
    pub actions: Vec<PlanAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStepResult {
    pub step: usize,
    pub op: String,
    pub result: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanReport {
    pub ok: bool,
    pub dry_run: bool,
    pub title: String,
    pub steps: Vec<PlanStepResult>,
}

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

fn as_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    match args.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s),
        Some(Value::String(_)) | None => Err(EvoError::Validation(format!(
            "missing required string argument '{key}'"
        ))),
        Some(_) => Err(EvoError::Validation(format!(
            "argument '{key}' must be a string"
        ))),
    }
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(EvoError::Validation(format!(
            "argument '{key}' must be a string"
        ))),
    }
}

fn opt_num(args: &Value, key: &str) -> Result<Option<f64>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => as_number(v)
            .map(Some)
            .ok_or_else(|| EvoError::Validation(format!("argument '{key}' must be a number"))),
    }
}

fn req_num(args: &Value, key: &str) -> Result<f64> {
    opt_num(args, key)?
        .ok_or_else(|| EvoError::Validation(format!("missing required numeric argument '{key}'")))
}

fn order_id_arg(args: &Value) -> Result<&str> {
    if let Some(s) = args.get("order_id").and_then(Value::as_str) {
        return Ok(s);
    }
    if let Some(s) = args.get("id").and_then(Value::as_str) {
        return Ok(s);
    }
    Err(EvoError::Validation(
        "missing required string argument 'order_id'".into(),
    ))
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

/// Execute one business operation against `db` and return its JSON result.
pub fn execute_action(db: &mut Database, op: &str, args: &Value) -> Result<Value> {
    let empty = Value::Null;
    let args = if args.is_null() { &empty } else { args };

    match op {
        "create_customer" => {
            let customer = ops::create_customer(
                db,
                req_str(args, "name")?,
                opt_str(args, "contact")?.unwrap_or(""),
                opt_str(args, "email")?.unwrap_or(""),
                opt_str(args, "phone")?.unwrap_or(""),
                opt_num(args, "credit_limit")?.unwrap_or(0.0),
            )?;
            Ok(serde_json::to_value(customer)?)
        }
        "create_supplier" => {
            let supplier = ops::create_supplier(
                db,
                req_str(args, "name")?,
                opt_str(args, "contact")?.unwrap_or(""),
                opt_str(args, "email")?.unwrap_or(""),
                opt_str(args, "phone")?.unwrap_or(""),
            )?;
            Ok(serde_json::to_value(supplier)?)
        }
        "create_item" => {
            let item = ops::create_item(
                db,
                req_str(args, "sku")?,
                req_str(args, "name")?,
                opt_str(args, "uom")?.unwrap_or(""),
                opt_num(args, "unit_price")?.unwrap_or(0.0),
                opt_num(args, "reorder_point")?.unwrap_or(0.0),
            )?;
            Ok(serde_json::to_value(item)?)
        }
        "create_warehouse" => {
            let warehouse = ops::create_warehouse(db, req_str(args, "name")?)?;
            Ok(serde_json::to_value(warehouse)?)
        }
        "stock_in" => {
            let mv = ops::stock_in(
                db,
                req_str(args, "sku")?,
                opt_str(args, "warehouse")?,
                req_num(args, "qty")?,
                opt_str(args, "reference")?.unwrap_or(""),
            )?;
            Ok(serde_json::to_value(mv)?)
        }
        "stock_out" => {
            let mv = ops::stock_out(
                db,
                req_str(args, "sku")?,
                opt_str(args, "warehouse")?,
                req_num(args, "qty")?,
                opt_str(args, "reference")?.unwrap_or(""),
            )?;
            Ok(serde_json::to_value(mv)?)
        }
        "create_sales_order" => {
            let customer = req_str(args, "customer")?;
            let lines_value = args.get("lines").and_then(Value::as_array).ok_or_else(|| {
                EvoError::Validation("missing required array argument 'lines'".into())
            })?;
            if lines_value.is_empty() {
                return Err(EvoError::Validation("'lines' must not be empty".into()));
            }
            let mut lines: Vec<ops::OrderLineInput> = Vec::with_capacity(lines_value.len());
            for (i, line) in lines_value.iter().enumerate() {
                let sku = line
                    .get("sku")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        EvoError::Validation(format!("lines[{i}]: missing string 'sku'"))
                    })?;
                let qty = line.get("qty").and_then(as_number).ok_or_else(|| {
                    EvoError::Validation(format!("lines[{i}]: missing numeric 'qty'"))
                })?;
                let unit_price = match line.get("unit_price") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(as_number(v).ok_or_else(|| {
                        EvoError::Validation(format!(
                            "lines[{i}]: 'unit_price' must be a number"
                        ))
                    })?),
                };
                lines.push((sku.to_string(), qty, unit_price));
            }
            let order = ops::create_sales_order(
                db,
                customer,
                &lines,
                opt_str(args, "notes")?.unwrap_or(""),
            )?;
            Ok(serde_json::to_value(order)?)
        }
        "confirm_sales_order" => {
            let order = ops::confirm_sales_order(db, order_id_arg(args)?)?;
            Ok(serde_json::to_value(order)?)
        }
        "fulfill_sales_order" => {
            let order = ops::fulfill_sales_order(db, order_id_arg(args)?)?;
            Ok(serde_json::to_value(order)?)
        }
        "cancel_sales_order" => {
            let order = ops::cancel_sales_order(db, order_id_arg(args)?)?;
            Ok(serde_json::to_value(order)?)
        }
        other => Err(EvoError::Validation(format!(
            "unknown op '{other}' (call list_operations to see supported ops)"
        ))),
    }
}

/// Run every action of a plan, all-or-nothing. With `dry_run` the database is
/// left untouched and only the report is returned.
///
/// Inside `args`, the exact string `"$last"` is replaced by the `id` of the
/// previous step's result, which lets a plan chain
/// `create_sales_order -> confirm_sales_order -> fulfill_sales_order`
/// without hard-coding the generated order id.
pub fn execute_plan(db: &mut Database, plan: &Plan, dry_run: bool) -> Result<PlanReport> {
    if plan.actions.is_empty() {
        return Err(EvoError::Validation("plan has no actions".into()));
    }
    let mut work = db.clone();
    let mut steps = Vec::with_capacity(plan.actions.len());
    let mut last_id: Option<String> = None;

    for (i, action) in plan.actions.iter().enumerate() {
        let mut args = action.args.clone();
        if let Some(id) = &last_id {
            replace_last(&mut args, id);
        } else if has_last(&args) {
            return Err(EvoError::Validation(format!(
                "step {} ({}): \"$last\" needs a previous step that returns an id",
                i + 1,
                action.op
            )));
        }
        let result = execute_action(&mut work, &action.op, &args)
            .map_err(|e| EvoError::Other(format!("step {} ({}) failed: {e}", i + 1, action.op)))?;
        last_id = result.get("id").and_then(Value::as_str).map(str::to_string);
        steps.push(PlanStepResult {
            step: i + 1,
            op: action.op.clone(),
            result,
        });
    }
    if !dry_run {
        *db = work;
    }
    Ok(PlanReport {
        ok: true,
        dry_run,
        title: plan.title.clone(),
        steps,
    })
}

fn replace_last(value: &mut Value, id: &str) {
    match value {
        Value::String(s) if s == "$last" => *s = id.to_string(),
        Value::Array(items) => {
            for item in items {
                replace_last(item, id);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                replace_last(item, id);
            }
        }
        _ => {}
    }
}

fn has_last(value: &Value) -> bool {
    match value {
        Value::String(s) => s == "$last",
        Value::Array(items) => items.iter().any(has_last),
        Value::Object(map) => map.values().any(has_last),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_plan() -> Plan {
        serde_json::from_value(json!({
            "title": "First sale",
            "actions": [
                {"op": "create_customer", "args": {"name": "Acme"}},
                {"op": "create_item", "args": {"sku": "A-1", "name": "Widget", "unit_price": 5.0}},
                {"op": "stock_in", "args": {"sku": "A-1", "qty": 10}},
                {"op": "create_sales_order", "args": {"customer": "Acme", "lines": [{"sku": "A-1", "qty": 2}]}},
                {"op": "confirm_sales_order", "args": {"order_id": "SO-0001"}},
                {"op": "fulfill_sales_order", "args": {"order_id": "SO-0001"}}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn plan_runs_end_to_end() {
        let mut db = Database::default();
        let report = execute_plan(&mut db, &demo_plan(), false).unwrap();
        assert_eq!(report.steps.len(), 6);
        assert_eq!(db.sales_orders.len(), 1);
        assert_eq!(
            db.sales_orders[0].status,
            crate::model::OrderStatus::Fulfilled
        );
        assert_eq!(ops::stock_on_hand(&db, "A-1", None), 8.0);
    }

    #[test]
    fn dry_run_does_not_touch_db() {
        let mut db = Database::default();
        let report = execute_plan(&mut db, &demo_plan(), true).unwrap();
        assert!(report.dry_run);
        assert!(db.customers.is_empty());
        assert!(db.sales_orders.is_empty());
    }

    #[test]
    fn failed_plan_is_atomic() {
        let mut db = Database::default();
        let plan: Plan = serde_json::from_value(json!({
            "actions": [
                {"op": "create_customer", "args": {"name": "Acme"}},
                {"op": "stock_out", "args": {"sku": "NOPE", "qty": 1}}
            ]
        }))
        .unwrap();
        let err = execute_plan(&mut db, &plan, false).unwrap_err();
        assert!(err.to_string().contains("step 2"));
        assert!(db.customers.is_empty(), "step 1 must be rolled back");
    }

    #[test]
    fn last_placeholder_chains_generated_ids() {
        let mut db = Database::default();
        let plan: Plan = serde_json::from_value(json!({
            "title": "chained sale",
            "actions": [
                {"op": "create_customer", "args": {"name": "Acme"}},
                {"op": "create_item", "args": {"sku": "A-1", "name": "Widget", "unit_price": 5.0}},
                {"op": "stock_in", "args": {"sku": "A-1", "qty": 10}},
                {"op": "create_sales_order", "args": {"customer": "Acme", "lines": [{"sku": "A-1", "qty": 2}]}},
                {"op": "confirm_sales_order", "args": {"order_id": "$last"}},
                {"op": "fulfill_sales_order", "args": {"order_id": "$last"}}
            ]
        }))
        .unwrap();
        let report = execute_plan(&mut db, &plan, false).unwrap();
        assert_eq!(report.steps.len(), 6);
        assert_eq!(
            db.sales_orders[0].status,
            crate::model::OrderStatus::Fulfilled
        );
    }

    #[test]
    fn last_placeholder_without_previous_step_is_rejected() {
        let mut db = Database::default();
        let plan: Plan = serde_json::from_value(json!({
            "actions": [{"op": "confirm_sales_order", "args": {"order_id": "$last"}}]
        }))
        .unwrap();
        let err = execute_plan(&mut db, &plan, false).unwrap_err();
        assert!(err.to_string().contains("$last"));
    }

    #[test]
    fn unknown_op_is_reported() {
        let mut db = Database::default();
        let err = execute_action(&mut db, "explode", &json!({})).unwrap_err();
        assert!(err.to_string().contains("unknown op"));
    }

    #[test]
    fn numeric_strings_are_accepted() {
        let mut db = Database::default();
        execute_action(
            &mut db,
            "create_item",
            &json!({"sku": "S1", "name": "S", "unit_price": "3.5"}),
        )
        .unwrap();
        let order = execute_action(
            &mut db,
            "create_sales_order",
            &json!({"customer": "nobody", "lines": [{"sku": "S1", "qty": "2"}]}),
        );
        assert!(order.is_err()); // customer missing -> still a clean validation error
        assert_eq!(db.items[0].unit_price, 3.5);
    }

    #[test]
    fn wrong_typed_optional_strings_are_rejected() {
        let mut db = Database::default();
        let err = execute_action(
            &mut db,
            "create_customer",
            &json!({"name": "Acme", "email": 12345}),
        )
        .unwrap_err();
        assert!(err.to_string().contains("email"), "{err}");
        assert!(err.to_string().contains("must be a string"), "{err}");
        assert!(db.customers.is_empty());

        let err = execute_action(
            &mut db,
            "create_item",
            &json!({"sku": "S1", "name": "S", "uom": ["pcs"]}),
        )
        .unwrap_err();
        assert!(err.to_string().contains("uom"), "{err}");
        assert!(db.items.is_empty());

        // Absent and explicit null optional strings keep their defaults.
        let customer = execute_action(
            &mut db,
            "create_customer",
            &json!({"name": "Acme", "contact": null}),
        )
        .unwrap();
        assert_eq!(customer["contact"], "");
    }

    #[test]
    fn invalid_line_unit_price_is_rejected_instead_of_defaulting() {
        let mut db = Database::default();
        execute_action(&mut db, "create_customer", &json!({"name": "Acme"})).unwrap();
        execute_action(
            &mut db,
            "create_item",
            &json!({"sku": "S1", "name": "S", "unit_price": 5.0}),
        )
        .unwrap();
        let err = execute_action(
            &mut db,
            "create_sales_order",
            &json!({
                "customer": "Acme",
                "lines": [{"sku": "S1", "qty": 2, "unit_price": "not-a-number"}]
            }),
        )
        .unwrap_err();
        assert!(err.to_string().contains("unit_price"), "{err}");
        assert!(db.sales_orders.is_empty());

        // Explicit numeric strings still work, and null keeps the default price.
        let order = execute_action(
            &mut db,
            "create_sales_order",
            &json!({
                "customer": "Acme",
                "lines": [
                    {"sku": "S1", "qty": 1, "unit_price": "7.5"},
                    {"sku": "S1", "qty": 1, "unit_price": null}
                ]
            }),
        )
        .unwrap();
        assert_eq!(order["lines"][0]["unit_price"], 7.5);
        assert_eq!(order["lines"][1]["unit_price"], 5.0);
        assert_eq!(order["total"], 12.5);
    }
}
