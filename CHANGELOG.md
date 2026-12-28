# Changelog

All notable changes to EvoERP are recorded here. Format follows
[Keep a Changelog](https://keepachangelog.com/); versioning is SemVer.

## [0.3.0] - 2026-12-28

### Changed
- `stock_levels` 先一次性归集库存流水再生成 item x warehouse 行，复杂度从 O(items × warehouses × moves) 降为 O(moves + items × warehouses)。
- `business_report` 预建客户与物料索引，去掉报表循环里的线性查找。
- `Store::save` 使用带 PID 的临时文件并 `fsync`，重命名失败时兼容 Windows 覆盖语义。

## [0.2.0] — 2026-12-28

### Added

- `evoerp report [--json]` business report: orders by status, fulfilled revenue, open order value, average fulfilled order, sales by customer and item, inventory valuation and low-stock list (`evoerp_core::ops::business_report`).
- MCP tool `get_report` (20 tools total) and unit tests for the aggregated report.
- Unified engineering files: issue templates, PR template, Dependabot config, README badges and `repository` metadata.

### Changed

- License switched to **MIT + NO CLAUDE License (MITNC-1.0)**
  (`LicenseRef-MITNC-1.0`): source-available, not OSI-approved and not a
  non-commercial license; Anthropic / Claude and related Excluded Parties
  receive no license. `Cargo.toml` now uses `license-file = "LICENSE"`.
- Added `CODE_OF_CONDUCT.md`; README / docs updated accordingly.

## [0.1.0] — 2026-12-27

First public skeleton: the AI control layer, the ERP business-semantic layer
and the AI business orchestration layer, in pure Rust.

### Added

- `evoerp-core`: domain model (`Customer`, `Supplier`, `Item`, `Warehouse`,
  `StockMove`, `SalesOrder`, `StockLevel`), single-file JSON store with
  atomic writes, and business operations:
  - master data: `create_customer`, `create_supplier`, `create_item`,
    `create_warehouse`
  - stock: `stock_in`, `stock_out`, derived `stock_levels`, reorder-point flag
  - sales orders: `create_sales_order`, `confirm_sales_order` (credit-limit
    check), `fulfill_sales_order` (stock check + deduction + ledger),
    `cancel_sales_order`, status machine draft → confirmed → fulfilled /
    cancelled
- Business-semantic registry (`semantics::entities`) with fields, types and
  relations for 7 entities.
- Plans: `Plan` / `PlanAction` / `execute_plan` — atomic, `dry_run`, and the
  `"$last"` placeholder to reuse the previous step's `id`.
- `evoerp-agent`: semantic prompt generated from the same `op_specs()` and
  entity registry as the MCP tools; OpenAI-compatible chat-completions client
  (`ureq`), tolerant plan parsing (code fences, surrounding prose).
- `evoerp-cli`: binary `evoerp` with `init`, `version`, `status`, `describe`,
  `customer`, `supplier`, `item`, `warehouse`, `stock`, `order`, `plan`,
  `ask`, `mcp`; global `--data`, `--json`.
- MCP stdio server with 19 tools (8 read-only, 10 operations, `run_plan`),
  protocol versions 2024-11-05 / 2025-03-26 / 2025-06-18.
- Docs: principles (source document), architecture, semantics, MCP,
  selection checklist v0.1, roadmap.
- CI: fmt, clippy `-D warnings`, tests on Ubuntu/macOS/Windows, MCP smoke
  test script `scripts/mcp_smoke.sh`.
