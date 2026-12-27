# Business semantics (业务语义层)

The semantic layer is the contract between AI and EvoERP. It is defined once
in `crates/evoerp-core/src/semantics.rs` (entities) and
`crates/evoerp-core/src/plan.rs` (`op_specs()`), and is served to AI agents
through the MCP tools `list_entities`, `describe_entity` and `list_operations`
(and into the LLM prompt of `evoerp ask`).

## Entities (7)

| entity | 中文 | storage | key fields |
| --- | --- | --- | --- |
| `customer` | 客户 | `customers[]` | id, name, contact, email, phone, credit_limit |
| `supplier` | 供应商 | `suppliers[]` | id, name, contact, email, phone |
| `item` | 物料 | `items[]` | id, sku, name, uom, unit_price, reorder_point |
| `warehouse` | 仓库 | `warehouses[]` | id, name |
| `stock` | 库存 (derived) | computed | sku, warehouse_id, on_hand, reorder_point, below_reorder_point |
| `stock_move` | 库存流水 | `stock_moves[]` | id, sku, warehouse_id, qty, direction (in/out), reference, at |
| `sales_order` | 销售订单 | `sales_orders[]` | id, customer_id, status, lines[], total, notes, timestamps |

### Relations

```
customer 1 ──── n sales_order          (sales_order.customer_id → customer.id)
item     1 ──── n stock_move           (stock_move.sku → item.sku)
item     1 ──── n sales_order.lines    (line.sku → item.sku)
warehouse 1 ─── n stock_move           (stock_move.warehouse_id → warehouse.id)
stock    = derived from stock_move     (on_hand = Σ in − Σ out)
```

### Sales order state machine

```
draft ──confirm──▶ confirmed ──fulfill──▶ fulfilled
  │                   │
  └──cancel───────────┴──▶ cancelled
```

- `confirm_sales_order` — only from `draft`. Runs the credit-limit check:
  when `customer.credit_limit > 0`, the customer's confirmed (not yet
  fulfilled) order value + this order must be ≤ credit_limit.
- `fulfill_sales_order` — only from `confirmed`. Aggregates demand per SKU,
  checks `stock_on_hand` in the default warehouse, then writes one `out`
  stock move per SKU with `reference = SO-xxxx`. Short stock ⇒ error, no
  partial deduction, the order stays `confirmed`.
- `cancel_sales_order` — only from `draft` or `confirmed`.

## Operations (10)

`list_operations` returns `{name, summary, args}` where `args` is a JSON
Schema. Every operation is also an MCP tool with the same name and schema.

| op | args (required first) | result |
| --- | --- | --- |
| `create_customer` | `name`; optional contact, email, phone, credit_limit | customer |
| `create_supplier` | `name`; optional contact, email, phone | supplier |
| `create_item` | `sku`, `name`; optional uom, unit_price, reorder_point | item |
| `create_warehouse` | `name` | warehouse |
| `stock_in` | `sku`, `qty`; optional warehouse, reference | stock_move |
| `stock_out` | `sku`, `qty`; optional warehouse, reference | stock_move |
| `create_sales_order` | `customer` (name or id), `lines` = `[{sku, qty, unit_price?}]`; optional notes | sales_order (draft) |
| `confirm_sales_order` | `order_id` | sales_order (confirmed) |
| `fulfill_sales_order` | `order_id` | sales_order (fulfilled) |
| `cancel_sales_order` | `order_id` | sales_order (cancelled) |

`order_id` also accepts the `id` key. Numeric strings are accepted wherever a
number is expected (`"qty": "5"` works), because LLMs sometimes quote numbers.

## Plans

```json
{
  "title": "First sale",
  "actions": [
    {"op": "create_customer", "args": {"name": "Acme"}},
    {"op": "create_item", "args": {"sku": "A-1", "name": "Widget", "unit_price": 5}},
    {"op": "stock_in", "args": {"sku": "A-1", "qty": 10}},
    {"op": "create_sales_order", "args": {"customer": "Acme", "lines": [{"sku": "A-1", "qty": 2}]}},
    {"op": "confirm_sales_order", "args": {"order_id": "$last"}},
    {"op": "fulfill_sales_order", "args": {"order_id": "$last"}}
  ]
}
```

- **Atomic** — the plan runs on a clone of the database; any failure aborts
  the whole plan and the stored data is untouched.
- **`dry_run`** — validates and executes against the clone, returns the
  report, writes nothing.
- **`$last`** — inside any `args` string, the exact value `$last` is replaced
  by the `id` of the previous step's result (e.g. the `SO-0001` returned by
  `create_sales_order`). Using `$last` in step 1 is a validation error.

## Error contract

All validation errors are plain text messages an LLM can read and correct
against, e.g.:

```
validation error: credit limit exceeded for customer Acme: limit 1000.00, outstanding 600.00, order 500.00
insufficient stock for SKU-001: requested 5, available 2
conflict: order SO-0001 is fulfilled, only a confirmed order can be fulfilled
not found: customer 'nobody'
```

Inside a plan, errors are prefixed with the failing step:
`step 2 (stock_out) failed: ...`.