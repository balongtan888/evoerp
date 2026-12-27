# Security policy

## Supported versions

Only the latest released version of EvoERP receives security fixes.

## Reporting a vulnerability

Please **do not** open a public issue for a security problem. Instead, use
GitHub's private vulnerability reporting on this repository (Security →
Report a vulnerability) or contact the maintainer listed on the GitHub
profile.

Please include:

- a description of the issue and its impact;
- steps to reproduce (or a proof of concept);
- the affected version / commit.

We aim to acknowledge reports within a few days and will credit reporters
unless they prefer otherwise.

## Scope notes

- EvoERP v0.1 works on a local JSON file (`evoerp.json`) supplied with
  `--data`. Treat that file as sensitive business data: it contains
  customer and order records in clear text.
- `evoerp mcp` reads JSON-RPC from stdin and writes to stdout. It performs
  **no network calls**; all model traffic happens in `evoerp ask` (or in the
  MCP client you connect).
- `evoerp ask` sends the user's request text and the EvoERP semantic model
  to the OpenAI-compatible endpoint configured in `EVOERP_LLM_BASE_URL`.
  Do not point it at an endpoint you do not trust with that data.
- The `"$last"` placeholder and `run_plan` execute only the operations in
  `list_operations`; there is no shell, file-system or network capability
  behind them.
