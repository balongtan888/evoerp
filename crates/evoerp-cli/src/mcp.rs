//! MCP (Model Context Protocol) stdio server.
//!
//! Newline-delimited JSON-RPC 2.0 on stdin/stdout; logs go to stderr.
//! Supported methods: `initialize`, `ping`, `tools/list`, `tools/call`
//! (notifications such as `notifications/initialized` are accepted silently).

use std::io::{self, BufRead, Write};
use std::path::Path;

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

use evoerp_core::ops;
use evoerp_core::plan::{execute_action, execute_plan, op_specs, Plan, PlanAction};
use evoerp_core::semantics;
use evoerp_core::store::Store;

const PROTOCOLS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
const DEFAULT_PROTOCOL: &str = "2025-06-18";

enum RpcError {
    MethodNotFound(String),
    InvalidParams(String),
}

pub fn serve(data_path: &Path) -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve_io(stdin.lock(), stdout.lock(), data_path)
}

fn serve_io<R: BufRead, W: Write>(input: R, mut out: W, data_path: &Path) -> Result<()> {
    for line in input.lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                let msg = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {"code": -32700, "message": format!("parse error: {e}")}
                });
                writeln!(out, "{msg}")?;
                out.flush()?;
                continue;
            }
        };
        // Per JSON-RPC 2.0 a notification is a request that omits the `id`
        // member entirely; an explicit `"id": null` is still a request and
        // must receive a response (with `"id": null`).
        let Some(id) = request.get("id").cloned() else {
            continue;
        };
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);

        let response = match dispatch(method, &params, data_path) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(RpcError::MethodNotFound(m)) => json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": format!("method not found: {m}")}
            }),
            Err(RpcError::InvalidParams(m)) => json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": -32602, "message": m}
            }),
        };
        writeln!(out, "{}", serde_json::to_string(&response)?)?;
        out.flush()?;
    }
    Ok(())
}

fn dispatch(
    method: &str,
    params: &Value,
    data_path: &Path,
) -> std::result::Result<Value, RpcError> {
    match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tool_defs()})),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::InvalidParams("tools/call needs params.name".into()))?;
            let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
            match call_tool(name, &arguments, data_path) {
                Ok(value) => Ok(json!({
                    "content": [{"type": "text", "text": pretty(&value)}],
                    "isError": false
                })),
                Err(e) => Ok(json!({
                    "content": [{"type": "text", "text": format!("Error: {e}")}],
                    "isError": true
                })),
            }
        }
        other => Err(RpcError::MethodNotFound(other.to_string())),
    }
}

fn initialize(params: &Value) -> Value {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_PROTOCOL);
    let protocol = if PROTOCOLS.contains(&requested) {
        requested
    } else {
        DEFAULT_PROTOCOL
    };
    json!({
        "protocolVersion": protocol,
        "capabilities": {"tools": {"listChanged": false}},
        "serverInfo": {"name": "evoerp", "title": "EvoERP", "version": env!("CARGO_PKG_VERSION")},
        "instructions": "EvoERP business MCP server. Call list_entities and list_operations to learn the semantic model, then use the typed tools or run_plan to read and change business data. Data lives in one JSON file; every write is atomic."
    })
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
}

fn call_tool(name: &str, args: &Value, data_path: &Path) -> Result<Value> {
    // Semantic-model tools never touch the data file.
    match name {
        "list_entities" => {
            let rows: Vec<Value> = semantics::entities()
                .iter()
                .map(|e| {
                    json!({
                        "name": e.name,
                        "label": e.label,
                        "description": e.description,
                        "storage": e.storage
                    })
                })
                .collect();
            return Ok(json!(rows));
        }
        "describe_entity" => {
            let entity = args
                .get("entity")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("missing required string argument 'entity'"))?;
            let def = semantics::entity(entity)
                .ok_or_else(|| anyhow!("unknown entity '{entity}' (see list_entities)"))?;
            return Ok(serde_json::to_value(def)?);
        }
        "list_operations" => return Ok(serde_json::to_value(op_specs())?),
        _ => {}
    }

    let mut store = Store::open(data_path)?;
    match name {
        "evoerp_status" => Ok(ops::business_summary(&store.db)),
        "get_report" => Ok(ops::business_report(&store.db)),
        "list_customers" => Ok(json!({
            "count": store.db.customers.len(),
            "customers": store.db.customers
        })),
        "list_suppliers" => Ok(json!({
            "count": store.db.suppliers.len(),
            "suppliers": store.db.suppliers
        })),
        "list_items" => Ok(json!({
            "count": store.db.items.len(),
            "items": store.db.items
        })),
        "list_warehouses" => Ok(json!({
            "count": store.db.warehouses.len(),
            "warehouses": store.db.warehouses
        })),
        "list_stock" => {
            let mut levels = ops::stock_levels(&store.db);
            if let Some(sku) = args.get("sku").and_then(Value::as_str) {
                levels.retain(|l| l.sku.eq_ignore_ascii_case(sku));
            }
            Ok(json!({"count": levels.len(), "stock": levels}))
        }
        "list_orders" => {
            let mut orders: Vec<&evoerp_core::model::SalesOrder> =
                store.db.sales_orders.iter().collect();
            if let Some(status) = args.get("status").and_then(Value::as_str) {
                let want = status.to_lowercase();
                orders.retain(|o| o.status.as_str() == want);
            }
            Ok(json!({"count": orders.len(), "sales_orders": orders}))
        }
        "run_plan" => {
            let actions_value = args
                .get("actions")
                .ok_or_else(|| anyhow!("missing required array argument 'actions'"))?;
            let actions: Vec<PlanAction> = serde_json::from_value(actions_value.clone())
                .map_err(|e| anyhow!("invalid actions: {e}"))?;
            let plan = Plan {
                title: args
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                actions,
            };
            let dry_run = match args.get("dry_run") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(value)) => *value,
                Some(other) => {
                    return Err(anyhow!(
                        "argument 'dry_run' must be a boolean, got {other}"
                    ))
                }
            };
            let report = execute_plan(&mut store.db, &plan, dry_run)?;
            if !dry_run {
                store.save()?;
            }
            Ok(serde_json::to_value(report)?)
        }
        _ => {
            let is_op = op_specs().iter().any(|s| s.name == name);
            if !is_op {
                return Err(anyhow!("unknown tool '{name}' (see tools/list)"));
            }
            let result = execute_action(&mut store.db, name, args)?;
            store.save()?;
            Ok(result)
        }
    }
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema
    })
}

fn empty_schema() -> Value {
    json!({"type": "object", "properties": {}})
}

/// The tool list: read-only query tools + every operation from `op_specs()`
/// (same names, same argument schemas) + `run_plan`.
fn tool_defs() -> Vec<Value> {
    let mut tools = vec![
        tool(
            "evoerp_status",
            "Business summary: entity counts, order status counts, open order value, low-stock count.",
            empty_schema(),
        ),
        tool(
            "get_report",
            "Aggregated business report: sales by customer and item, fulfilled revenue, open order value, inventory valuation and low-stock list.",
            empty_schema(),
        ),
        tool(
            "list_entities",
            "List the EvoERP business entities (semantic model) with name, label and description.",
            empty_schema(),
        ),
        tool(
            "describe_entity",
            "Describe one entity: fields, types and relations.",
            json!({
                "type": "object",
                "properties": {
                    "entity": {"type": "string", "description": "Entity name, e.g. customer, item, stock, sales_order"}
                },
                "required": ["entity"]
            }),
        ),
        tool(
            "list_operations",
            "List every operation accepted by run_plan (name, summary, args JSON Schema).",
            empty_schema(),
        ),
        tool("list_customers", "List customers.", empty_schema()),
        tool("list_suppliers", "List suppliers.", empty_schema()),
        tool("list_items", "List items (SKUs).", empty_schema()),
        tool("list_warehouses", "List warehouses.", empty_schema()),
        tool(
            "list_stock",
            "Stock levels per item x warehouse (derived from stock moves).",
            json!({
                "type": "object",
                "properties": {"sku": {"type": "string", "description": "Optional SKU filter"}}
            }),
        ),
        tool(
            "list_orders",
            "List sales orders, optionally filtered by status.",
            json!({
                "type": "object",
                "properties": {
                    "status": {"type": "string", "enum": ["draft", "confirmed", "fulfilled", "cancelled"]}
                }
            }),
        ),
    ];

    for spec in op_specs() {
        tools.push(tool(spec.name, spec.summary, spec.args.clone()));
    }

    tools.push(tool(
        "run_plan",
        "Execute an ordered list of operations atomically (all-or-nothing). Use dry_run to preview.",
        json!({
            "type": "object",
            "properties": {
                "title": {"type": "string"},
                "dry_run": {"type": "boolean", "description": "Preview only; do not write"},
                "actions": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "op": {"type": "string"},
                            "args": {"type": "object"}
                        },
                        "required": ["op"]
                    }
                }
            },
            "required": ["actions"]
        }),
    ));

    tools
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "evoerp-mcp-{tag}-{}-{nanos}.json",
            std::process::id()
        ))
    }

    #[test]
    fn mcp_exposes_supplier_and_warehouse_listing_tools() {
        let defs = tool_defs();
        for expected in ["list_suppliers", "list_warehouses"] {
            assert!(
                defs.iter().any(|t| t["name"] == expected),
                "missing tool definition {expected}"
            );
        }
        let path = temp_path("lists");
        let _ = std::fs::remove_file(&path);
        call_tool("create_supplier", &json!({"name": "Acme Supply", "contact": "Bob"}), &path).unwrap();
        call_tool("create_warehouse", &json!({"name": "East"}), &path).unwrap();
        let suppliers = call_tool("list_suppliers", &json!({}), &path).unwrap();
        assert_eq!(suppliers["count"], 1);
        assert_eq!(suppliers["suppliers"][0]["name"], "Acme Supply");
        let warehouses = call_tool("list_warehouses", &json!({}), &path).unwrap();
        assert_eq!(warehouses["count"], 1);
        assert_eq!(warehouses["warehouses"][0]["name"], "East");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn jsonrpc_null_id_gets_a_response_while_notifications_stay_silent() {
        let path = temp_path("null-id");
        let _ = std::fs::remove_file(&path);
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}\n"
        );
        let mut out = Vec::new();
        serve_io(std::io::Cursor::new(input.as_bytes()), &mut out, &path).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1, "expected exactly one response: {text}");
        let response: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(response["id"], Value::Null);
        assert_eq!(response["result"], json!({}));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn run_plan_dry_run_must_be_boolean_and_never_miswrites() {
        let path = temp_path("dry-run");
        let _ = std::fs::remove_file(&path);
        let actions = json!([{"op": "create_warehouse", "args": {"name": "Main"}}]);

        let err = call_tool(
            "run_plan",
            &json!({"dry_run": "true", "actions": actions}),
            &path,
        )
        .unwrap_err();
        assert!(err.to_string().contains("dry_run"), "{err}");
        assert!(
            !path.exists(),
            "a string dry_run flag must not be treated as a real write"
        );

        let report = call_tool(
            "run_plan",
            &json!({"dry_run": true, "actions": actions}),
            &path,
        )
        .unwrap();
        assert_eq!(report["dry_run"], json!(true));
        assert!(!path.exists(), "dry_run preview must not persist the store");

        let report = call_tool(
            "run_plan",
            &json!({"dry_run": false, "actions": actions}),
            &path,
        )
        .unwrap();
        assert_eq!(report["dry_run"], json!(false));
        assert!(path.exists(), "real run must persist the store");
        let _ = std::fs::remove_file(&path);
    }
}
