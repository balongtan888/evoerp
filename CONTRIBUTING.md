# Contributing to EvoERP

Thanks for your interest in EvoERP. Contributions of code, docs, bug reports
and design discussions are welcome.

## Ground rules

1. **Reuse first.** Before proposing a new subsystem, check whether a mature
   open-source crate (or an existing EvoERP module) already does it. Record
   the license and the alternative you compared against (see
   `docs/principles.md`, section 7).
2. **One surface, three entries.** A new business operation must be usable
   from the CLI, the MCP server and a plan — it is defined once in
   `evoerp-core` (`ops` + `op_specs`) and wired everywhere from there.
3. **No silent data loss.** If something cannot be done, return an error
   that says why; never silently skip a validation or a write.
4. **Keep `evoerp-core` dependency-light.** It must not depend on HTTP or on
   `evoerp-agent`.

## Development workflow

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
bash scripts/mcp_smoke.sh target/debug/evoerp
```

- Add unit tests under the `#[cfg(test)]` module of the file you change.
- Update `CHANGELOG.md` (Unreleased section) for user-visible changes.
- Update `docs/` when you add an entity, an operation or an MCP tool.
- Do not edit `Cargo.lock` by hand.

## Commit messages

Short imperative subject line, optional body explaining *why*. Example:

```
feat: add purchase orders and goods receipt

Adds PurchaseOrder + ReceivePurchaseOrder ops, an OpSpec each, and the
matching MCP tools. Closes #12.
```

## Reporting security issues

Please do not open a public issue for security problems — see `SECURITY.md`.
