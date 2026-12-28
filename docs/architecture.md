# Architecture

EvoERP v0.1 is a three-layer Rust workspace. Each layer has one
responsibility and a strict dependency direction:

```
evoerp-cli  ──▶  evoerp-agent  ──▶  evoerp-core
(CLI + MCP)      (LLM planner)       (semantics, store, rules, plans)
```

```
evoerp/
├── Cargo.toml                    workspace root
├── crates/
│   ├── evoerp-core/              no network, no agent dependency
│   │   ├── model.rs              Customer, Supplier, Item, Warehouse,
│   │   │                         StockMove, SalesOrder, StockLevel, Database
│   │   ├── semantics.rs          entity registry: fields, types, relations
│   │   ├── store.rs              evoerp.json load/save (atomic: tmp + rename)
│   │   ├── ops.rs                business rules + state machine + summary
│   │   └── plan.rs               OpSpec registry, execute_action, execute_plan
│   ├── evoerp-agent/
│   │   ├── prompt.rs             system prompt from op_specs() + entities()
│   │   └── llm.rs                OpenAI-compatible /chat/completions client
│   └── evoerp-cli/
│       ├── main.rs               clap subcommands
│       └── mcp.rs                MCP stdio server (JSON-RPC 2.0)
├── docs/
├── examples/
└── scripts/mcp_smoke.sh
```

## Mapping to the EvoERP principles (docs/principles.md §5)

| principle layer | v0.1 status |
| --- | --- |
| A. AI ERP 统一控制层 | ✅ `evoerp mcp` — 19 typed tools, fixed schemas, one control surface |
| B. ERP 业务语义层 | ✅ `semantics.rs` — 7 entities with fields, types, relations |
| C. AI 业务编排层 | ✅ `Plan` + `execute_plan` + `evoerp ask` (OpenAI-compatible) |
| D. AI 软件工程层 | — roadmap |
| E. AI 系统演进层 | — roadmap |
| F. AI 旧系统迁移层 | — roadmap |
| G. AI Agent 企业协同层 | — roadmap |

## Read path

```
client (CLI / MCP / plan)
        │
        ▼
evoerp_core::store::Store::open(path)
        │  reads evoerp.json (missing file → empty Database)
        ▼
evoerp_core::ops::*            or  evoerp_core::plan::execute_action()
        │  validation + mutation on the in-memory Database
        ▼
Store::save()                  atomic write: evoerp.json.tmp → rename
```

## Write path (plan)

```
natural language
      │  evoerp ask (evoerp-agent::llm::plan)
      ▼
Plan { title, actions: [ {op, args}, ... ] }
      │  execute_plan(&mut db, &plan, dry_run)
      │  1. clone the Database (all-or-nothing)
      │  2. for each action: resolve "$last" → execute_action
      │  3. any error → the caller's Database is left untouched
      ▼
PlanReport { ok, dry_run, title, steps: [ {step, op, result}, ... ] }
      │  !dry_run → Store::save()
```

The same `execute_action()` backs the MCP tools and the CLI subcommands, so
there is exactly one implementation of every business rule.

## Invariants

- **Stock is derived.** `stock_on_hand(sku, warehouse)` = Σ(in) − Σ(out)
  over the append-only `stock_moves` ledger. There is no mutable "qty"
  column that could drift.
- **Order state machine.** `draft → confirmed → fulfilled`, or `cancelled`
  from `draft`/`confirmed`. Other transitions return a conflict error.
- **Confirm checks credit.** If a customer has `credit_limit > 0`, the sum
  of their confirmed (not yet fulfilled) orders plus the order being
  confirmed must not exceed the limit.
- **Fulfil checks stock, then deducts.** Demand is aggregated per SKU across
  lines; if any SKU is short, nothing is deducted and the order stays
  `confirmed`.
- **Ids** are human-readable and monotonic: `CUST-0001`, `SUP-0001`,
  `ITEM-0001`, `WH-0001`, `MOVE-0001`, `SO-0001`.
- **Timestamps** are UTC RFC 3339, second precision (`2026-12-27T14:30:00Z`).
- **Money** is rounded to 2 decimals (`ops::round2`).

## Why these dependencies

| crate | license | role |
| --- | --- | --- |
| `serde`, `serde_json` | MIT OR Apache-2.0 | JSON (de)serialization of the model, plan and MCP messages |
| `clap` | MIT OR Apache-2.0 | CLI parsing (derive, env) |
| `anyhow` | MIT OR Apache-2.0 | error context in the CLI |
| `thiserror` | MIT OR Apache-2.0 | typed `EvoError` in core |
| `chrono` | MIT OR Apache-2.0 | RFC 3339 timestamps (clock only) |
| `ureq` | MIT OR Apache-2.0 | blocking HTTPS client for OpenAI-compatible endpoints (rustls, no C) |

All dependencies are OSI-approved and permissive (MIT / Apache-2.0); they
keep their own licenses, while the project's own code is source-available
under MITNC-1.0 (MIT + NO CLAUDE). See
[docs/selection.md](selection.md) for the full selection checklist and the
license traps found in the wider candidate list (n8n, Dify, Camunda, Redis,
AutoGen, ToolJet, Budibase).