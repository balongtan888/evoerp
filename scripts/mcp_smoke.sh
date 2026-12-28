#!/usr/bin/env bash
# End-to-end smoke test of the EvoERP MCP stdio server.
# Usage: scripts/mcp_smoke.sh [path-to-evoerp-binary]
set -euo pipefail

BIN="${1:-target/debug/evoerp}"
if [ ! -x "$BIN" ]; then
  echo "error: binary not found: $BIN (build it first: cargo build -p evoerp-cli)" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
DATA="$WORK/smoke.json"
OUT="$WORK/out.jsonl"

{
  printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"mcp-smoke","version":"0.1"}}}'
  printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
  printf '%s\n' '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_entities","arguments":{}}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"create_customer","arguments":{"name":"MCP 测试客户"}}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"create_item","arguments":{"sku":"MCP-1","name":"MCP 物料","unit_price":9.5}}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"stock_in","arguments":{"sku":"MCP-1","qty":20,"reference":"SMOKE"}}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"run_plan","arguments":{"actions":[{"op":"create_sales_order","args":{"customer":"MCP 测试客户","lines":[{"sku":"MCP-1","qty":3}]}},{"op":"confirm_sales_order","args":{"order_id":"SO-0001"}},{"op":"fulfill_sales_order","args":{"order_id":"SO-0001"}}]}}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"list_stock","arguments":{"sku":"MCP-1"}}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}'
} | "$BIN" --data "$DATA" mcp > "$OUT"

python3 - "$OUT" <<'PY'
import json
import sys

lines = [json.loads(line) for line in open(sys.argv[1], encoding="utf-8") if line.strip()]
assert len(lines) == 9, f"expected 9 responses (the notification has none), got {len(lines)}"

init = lines[0]["result"]
assert init["protocolVersion"] == "2025-06-18", init
assert init["serverInfo"]["name"] == "evoerp", init
assert "tools" in init["capabilities"], init

tools = lines[1]["result"]["tools"]
assert len(tools) == 20, f"expected 20 tools, got {len(tools)}"
names = {t["name"] for t in tools}
assert {"list_entities", "describe_entity", "get_report", "run_plan", "create_sales_order"} <= names

entities = json.loads(lines[2]["result"]["content"][0]["text"])
assert any(e["name"] == "customer" for e in entities)

for i in (3, 4, 5):
    assert lines[i]["result"]["isError"] is False, lines[i]

report = json.loads(lines[6]["result"]["content"][0]["text"])
assert report["ok"] is True and len(report["steps"]) == 3, report

stock = json.loads(lines[7]["result"]["content"][0]["text"])
assert stock["count"] == 1 and stock["stock"][0]["on_hand"] == 17.0, stock

assert lines[8]["result"]["isError"] is True, lines[8]
assert "unknown tool" in lines[8]["result"]["content"][0]["text"]

print("MCP smoke test passed: 20 tools, 9 responses")
PY
