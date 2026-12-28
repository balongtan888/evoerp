# MCP server

`evoerp mcp` runs a **Model Context Protocol** server over stdio
(newline-delimited JSON-RPC 2.0 on stdin/stdout; diagnostics go to stderr).
Any MCP client — Cursor, Windsurf, 豆包工作台, or your own
agent — can then read and change EvoERP business data.

## Client configuration

`.mcp.json` in the repository root:

```json
{
  "mcpServers": {
    "evoerp": {
      "command": "evoerp",
      "args": ["mcp"]
    }
  }
}
```

If `evoerp` is not on `PATH`, use an absolute path:

```json
{
  "mcpServers": {
    "evoerp": {
      "command": "C:\\Users\\you\\bin\\evoerp.exe",
      "args": ["mcp"]
    }
  }
}
```

The data file defaults to `evoerp.json` in the server's working directory;
override it with `--data /path/to/evoerp.json` (or `EVOERP_DATA`), e.g.
`"args": ["--data", "/srv/evoerp/evoerp.json", "mcp"]`.

Protocol support: `initialize` (protocol versions `2024-11-05`, `2025-03-26`,
`2025-06-18`), `ping`, `tools/list`, `tools/call`, notifications
(`notifications/initialized`, `notifications/cancelled`, ...). Server info:
`name: evoerp`, `title: EvoERP`.

## Tools (20)

### Read-only (9)

| tool | arguments | returns |
| --- | --- | --- |
| `evoerp_status` | — | counts, order status counts, open order value, low-stock count |
| `get_report` | — | aggregated report: sales by customer/item, fulfilled revenue, open order value, inventory valuation, low-stock list |
| `list_entities` | — | the 7 business entities (name, label, description, storage) |
| `describe_entity` | `{ "entity": "customer" }` | fields, types, relations of one entity |
| `list_operations` | — | all 10 operations with summary and args JSON Schema |
| `list_customers` | — | `{count, customers[]}` |
| `list_items` | — | `{count, items[]}` |
| `list_stock` | `{ "sku"?: "SKU-001" }` | `{count, stock[]}` (on_hand per item × warehouse) |
| `list_orders` | `{ "status"?: "draft" }` | `{count, sales_orders[]}` |

### Write operations (10)

Same names and same argument schemas as `list_operations`:

`create_customer`, `create_supplier`, `create_item`, `create_warehouse`,
`stock_in`, `stock_out`, `create_sales_order`, `confirm_sales_order`,
`fulfill_sales_order`, `cancel_sales_order`.

Each call executes the action and saves the data file atomically; the result
is the created / updated JSON object.

### `run_plan`

```json
{
  "title": "optional",
  "dry_run": false,
  "actions": [
    { "op": "create_sales_order", "args": { "customer": "Acme", "lines": [{ "sku": "A-1", "qty": 2 }] } },
    { "op": "confirm_sales_order", "args": { "order_id": "$last" } },
    { "op": "fulfill_sales_order", "args": { "order_id": "$last" } }
  ]
}
```

Runs the actions in order, all-or-nothing. `"$last"` resolves to the previous
step's returned `id`. Returns a `PlanReport`:

```json
{ "ok": true, "dry_run": false, "title": "...", "steps": [ { "step": 1, "op": "...", "result": {...} } ] }
```

## Example session (stdio)

```
→ {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"demo","version":"0.1"}}}
← {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"evoerp","title":"EvoERP","version":"0.1.0"},"instructions":"..."}}
→ {"jsonrpc":"2.0","method":"notifications/initialized"}
→ {"jsonrpc":"2.0","id":2,"method":"tools/list"}
← {"jsonrpc":"2.0","id":2,"result":{"tools":[... 20 tools ...]}}
→ {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"create_customer","arguments":{"name":"Acme"}}}
← {"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{...Customer JSON...}"}],"isError":false}}
```

Tool failures are returned as a normal result with `"isError": true` and an
`"Error: ..."` text message (never a protocol error), as the MCP spec
requires. Unknown tools, missing arguments and business-rule violations all
take this path.

## Security notes

- The server performs **no network calls**; it only reads/writes the data
  file passed via `--data`.
- Every tool call opens the data file fresh and writes atomically (temp file
  + rename), so external edits are picked up between calls.
- Single-writer assumption: two concurrent MCP servers writing the same file
  are not coordinated in v0.1.
- `scripts/mcp_smoke.sh` runs an end-to-end self-test of the server (used in
  CI): initialize, tools/list, create customer/item, stock in, run_plan,
  list stock, unknown-tool error — 9 responses, 20 tools.