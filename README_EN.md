# EvoERP — AI-native open-source ERP in pure Rust

> EvoERP is a pure-Rust, AI-native ERP foundation: a business-semantics layer
> plus an AI control layer. One binary (`evoerp`) provides both a **CLI** and
> an **MCP stdio server**, so AI assistants (ChatGPT, Cursor, ...) can
> understand customers, items, stock and sales orders and safely read or
> change business data through typed operations.

`evoerp` v0.1 implements only the part described in
[docs/principles.md](docs/principles.md) (Chinese): the **AI ERP control
layer**, the **ERP business-semantic layer** and the **AI business
orchestration layer** — on top of a minimal end-to-end business loop:
customers, suppliers, items, warehouses, the stock ledger and sales orders.

## What it gives you

- **A business map for AI (semantic layer)** — 7 entities (customer,
  supplier, item, warehouse, stock, stock_move, sales_order) with
  machine-readable fields, types and relations: `list_entities` /
  `describe_entity`.
- **A typed, bounded operation surface (control layer)** — 10 operations
  (create customer/supplier/item/warehouse, stock in/out, create/confirm/
  fulfill/cancel sales order), each with a JSON Schema. In MCP every
  operation is a tool; plus 9 read-only tools (`get_report` included) and `run_plan` — 20 tools total.
- **Executable plans (orchestration layer)** — a request becomes a
  `{"actions": [...]}` JSON plan; `run_plan` / `evoerp plan` validates and
  executes it atomically (any failure rolls the whole plan back), with
  `--dry-run` previews and a `"$last"` placeholder that reuses the previous
  step's returned id.
- **OpenAI-compatible model access** — `evoerp ask "..."` turns natural
  language into a plan using any `/chat/completions` endpoint (OpenAI,
  LiteLLM, vLLM, Ollama, ...).
- **Real business rules** — order state machine draft → confirmed →
  fulfilled / cancelled; credit-limit check on confirm; stock check and
  atomic deduction on fulfil; stock on hand = sum of the append-only stock
  ledger.
- **One file, no services, pure Rust** — data lives in a single `evoerp.json`
  written atomically; no database, no Docker, no Python.

## Build

```bash
git clone https://github.com/balongtan888/evoerp.git
cd evoerp
cargo build --release
./target/release/evoerp version
```

## Quick start (CLI)

```bash
evoerp init
evoerp customer add --name "Acme Trading" --phone 13800000001 --credit-limit 50000
evoerp item add --sku SKU-001 --name "CNC bracket" --unit-price 120 --reorder-point 10
evoerp stock in --sku SKU-001 --qty 50 --reference PO-0001
evoerp order create --customer "Acme Trading" --line SKU-001:5
evoerp order confirm SO-0001
evoerp order fulfill SO-0001
evoerp stock list
evoerp status
```

Every command accepts the global `--json` flag. `evoerp describe` prints the
business semantic model.

### Execute a plan

```bash
evoerp plan examples/demo_plan.json --dry-run
evoerp plan examples/demo_plan.json
```

### Natural language → plan

```bash
export EVOERP_LLM_BASE_URL=https://api.openai.com/v1
export EVOERP_LLM_API_KEY=sk-...
export EVOERP_LLM_MODEL=gpt-4o-mini

evoerp ask "Create a sales order for 5 x SKU-001 for Acme Trading, confirm and fulfil it"
evoerp ask "Create a sales order for 5 x SKU-001 for Acme Trading, confirm and fulfil it" --yes
```

## MCP

`evoerp mcp` is an MCP server over stdio (newline-delimited JSON-RPC 2.0;
protocol versions 2024-11-05 / 2025-03-26 / 2025-06-18):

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

See [docs/mcp.md](docs/mcp.md) (Chinese) for the full tool reference.

## Repository layout

```
crates/evoerp-core   domain model, JSON store, business rules, plan executor
crates/evoerp-agent  semantic prompt + OpenAI-compatible LLM client
crates/evoerp-cli    `evoerp` binary: CLI + MCP stdio server
docs/                principles, architecture, semantics, MCP, selection, roadmap
examples/            example plan
scripts/             mcp_smoke.sh (end-to-end MCP smoke test, used by CI)
```

Dependency direction: `evoerp-cli` → `evoerp-agent` → `evoerp-core`.

## License

Licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) — MIT-style terms for everyone except Anthropic / Claude and related Excluded Parties; source-available, not an OSI-approved open-source license and not a non-commercial license.
