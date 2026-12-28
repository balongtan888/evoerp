# Roadmap

## v0.1 — 2026-12-27 (released)

The AI control layer, business semantic layer and AI orchestration layer,
end to end:

- `evoerp-core`: domain model, JSON store (atomic write), 10 operations,
  entity semantic registry, `Plan` executor (`dry_run`, atomic, `$last`).
- `evoerp-agent`: prompt generated from the op/entity registry;
  OpenAI-compatible `/chat/completions` client; tolerant plan parser.
- `evoerp-cli`: `init`, `status`, `describe`, `customer`, `supplier`,
  `item`, `warehouse`, `stock`, `order`, `plan`, `ask`, `mcp`.
- MCP stdio server: 19 tools, protocol 2024-11-05 → 2025-06-18.
- CI: fmt, clippy `-D warnings`, tests (3 OS), MCP smoke.

## v0.2 — planned

- **Purchase side**: `purchase_order` entity, `create_purchase_order`,
  `receive_purchase_order` (writes `stock_in` with `reference = PO-xxxx`).
- **Invoices / AR-AP**: `invoice` entity for sales and purchase orders,
  paid/unpaid status; receivables summary.
- **Multi-warehouse**: choose warehouse on fulfilment; transfer moves.
- **Storage**: optional SQLite backend behind the same `Store` API
  (`rusqlite`), JSON remains the default.
- **Adapters**: ERPNext/Frappe REST adapter (read master data into the
  semantic layer) — only after the base-ERP license decision.
- **Planner**: conversation-aware `ask` (show diff of plan vs current data),
  confirmation prompts, retry on validation errors (plan repair loop).
- **Misc**: CSV import/export (planned); `evoerp report` summaries — **done** (`evoerp report` / MCP `get_report`).

## v0.3 — ideas

- Workflow engine integration for long-running approvals (see
  `docs/selection.md` §4 for candidates).
- AuthN/AuthZ and multi-tenant boundaries before any network-facing server.
- HTTP API (the CLI/MCP tool surface is already the contract).
- Observability: structured logs, OpenTelemetry traces on request.

## Later — the remaining EvoERP self-built layers

From `docs/principles.md` §5 (D–G, not started):

- **D. AI 软件工程层** — AI reads/analyzes/tests/refactors/upgrades EvoERP
  modules (e.g. module scaffolding, migration generation, test synthesis).
- **E. AI 系统演进层** — version analysis, dependency analysis, compatibility
  checks, upgrade suggestions, rollback.
- **F. AI 旧系统迁移层** — understand legacy ERP data structures, map
  business relations, migrate data and adapt interfaces.
- **G. AI Agent 企业协同层** — agents across modules and external enterprise
  systems coordinate tasks.

## Non-goals (v0.1)

- Not rewriting ERP basics (auth, queues, form designers, ...): reuse first
  (see `docs/principles.md` §4).
- No database server, no Docker requirement, no Python runtime.
- No network listener: the only network call is `evoerp ask` to the
  configured OpenAI-compatible endpoint.