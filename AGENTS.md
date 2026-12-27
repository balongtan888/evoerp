# AGENTS.md — notes for AI coding agents working on this repository

EvoERP is an AI-native, open-source ERP foundation written in pure Rust.
This file tells AI agents (Claude Code, Cursor, Codex, ...) and human
maintainers how the repository is organized and what the rules are.

## Repository map

```
crates/evoerp-core    business semantics, domain model, JSON store, operations, plan executor
crates/evoerp-agent   semantic prompt + OpenAI-compatible LLM client (ureq)
crates/evoerp-cli     `evoerp` binary: clap subcommands + MCP stdio server (src/mcp.rs)
docs/                 principles.md, architecture.md, semantics.md, mcp.md, roadmap.md, selection.md
examples/             example plan JSON
scripts/mcp_smoke.sh  end-to-end MCP stdio smoke test (used by CI)
```

Dependency direction: `evoerp-cli` → `evoerp-agent` → `evoerp-core`.
Never add a network/agent dependency to `evoerp-core`.

## Build & test

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
bash scripts/mcp_smoke.sh target/debug/evoerp
```

## Coding rules

- Pure Rust only; no Python, no C/C++ native libraries.
- Every mutating operation lives in `evoerp-core::ops` (or `plan::execute_action`)
  and must be reachable from **all three** entry points: CLI subcommand,
  MCP tool, and plan action.
- Adding a new operation = add the `ops` function + an `OpSpec` in
  `evoerp_core::plan::op_specs()` + dispatch in `execute_action()`. The MCP
  tool list and the LLM prompt are generated from `op_specs()` — do not
  duplicate them.
- Adding a new entity = add the struct in `model.rs` + a definition in
  `semantics.rs` (`entities()`) + document it in `docs/semantics.md`.
- JSON field names are a compatibility surface: add fields, don't rename or
  remove them without a CHANGELOG entry.
- Money is rounded to 2 decimals (`ops::round2`); quantities are `f64`.
- Timestamps are UTC RFC 3339 (`model::now_rfc3339`).
- Every validation failure must carry a message an LLM can act on.
- Plan execution is **all-or-nothing** (`execute_plan` works on a clone and
  commits only on full success); keep it that way.
- The `"$last"` placeholder inside plan args resolves to the previous step's
  `id` — don't break this contract.

## Useful commands

```bash
# run the MCP server (newline-delimited JSON-RPC on stdio)
cargo run -p evoerp-cli -- mcp

# dry-run the demo plan
cargo run -p evoerp-cli -- --data /tmp/demo.json plan examples/demo_plan.json --dry-run

# ask a model for a plan (needs EVOERP_LLM_BASE_URL / EVOERP_LLM_MODEL)
cargo run -p evoerp-cli -- ask "..."
```

## Known limitations (v0.1)

See `docs/roadmap.md`. Highlights: single JSON file (no concurrent writers),
no purchase orders / invoices yet, one default warehouse for fulfilment,
`evoerp ask` needs an external OpenAI-compatible endpoint, and the AI
software-engineering / evolution / migration layers (D–G in the principles
document) are not started yet.
