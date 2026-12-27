//! The ERP business semantic layer: machine-readable descriptions of every
//! entity, its fields and its relations. AI agents call `list_entities` and
//! `describe_entity` instead of guessing table and column names.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct EntityDef {
    pub name: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// Where the entity lives: `customers[]` etc., or `derived` for views.
    pub storage: &'static str,
    pub fields: Vec<FieldDef>,
    pub relations: Vec<RelationDef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FieldDef {
    pub name: &'static str,
    pub ty: &'static str,
    pub required: bool,
    pub description: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelationDef {
    pub from: &'static str,
    pub to: &'static str,
    pub kind: &'static str,
    pub description: &'static str,
}

fn field(
    name: &'static str,
    ty: &'static str,
    required: bool,
    description: &'static str,
) -> FieldDef {
    FieldDef {
        name,
        ty,
        required,
        description,
    }
}

fn relation(
    from: &'static str,
    to: &'static str,
    kind: &'static str,
    description: &'static str,
) -> RelationDef {
    RelationDef {
        from,
        to,
        kind,
        description,
    }
}

pub fn entities() -> Vec<EntityDef> {
    vec![
        EntityDef {
            name: "customer",
            label: "客户",
            description: "Buyers that sales orders are billed to / 客户主数据",
            storage: "customers[]",
            fields: vec![
                field("id", "string", true, "Generated id, e.g. CUST-0001"),
                field("name", "string", true, "Customer name (used to reference the customer)"),
                field("contact", "string", false, "Contact person"),
                field("email", "string", false, "Email address"),
                field("phone", "string", false, "Phone number"),
                field("credit_limit", "number", false, "Credit limit; 0 means not limited"),
                field("created_at", "string", true, "RFC 3339 creation time"),
            ],
            relations: vec![relation(
                "sales_order.customer_id",
                "customer.id",
                "many-to-one",
                "Every sales order belongs to exactly one customer",
            )],
        },
        EntityDef {
            name: "supplier",
            label: "供应商",
            description: "Vendors the company buys from / 供应商主数据",
            storage: "suppliers[]",
            fields: vec![
                field("id", "string", true, "Generated id, e.g. SUP-0001"),
                field("name", "string", true, "Supplier name"),
                field("contact", "string", false, "Contact person"),
                field("email", "string", false, "Email address"),
                field("phone", "string", false, "Phone number"),
                field("created_at", "string", true, "RFC 3339 creation time"),
            ],
            relations: vec![],
        },
        EntityDef {
            name: "item",
            label: "物料",
            description: "Materials / products, identified by a unique SKU / 物料主数据",
            storage: "items[]",
            fields: vec![
                field("id", "string", true, "Generated id, e.g. ITEM-0001"),
                field("sku", "string", true, "Unique SKU code (case-insensitive)"),
                field("name", "string", true, "Item name"),
                field("uom", "string", false, "Unit of measure, default pcs"),
                field("unit_price", "number", false, "Default sales unit price"),
                field("reorder_point", "number", false, "Low-stock warning threshold; 0 = disabled"),
                field("created_at", "string", true, "RFC 3339 creation time"),
            ],
            relations: vec![
                relation("stock_move.sku", "item.sku", "many-to-one", "Every stock move is for one item"),
                relation("sales_order.lines[].sku", "item.sku", "many-to-one", "Every order line references one item"),
            ],
        },
        EntityDef {
            name: "warehouse",
            label: "仓库",
            description: "Stock locations. The first warehouse is the default one / 仓库",
            storage: "warehouses[]",
            fields: vec![
                field("id", "string", true, "Generated id, e.g. WH-0001"),
                field("name", "string", true, "Warehouse name"),
                field("created_at", "string", true, "RFC 3339 creation time"),
            ],
            relations: vec![relation(
                "stock_move.warehouse_id",
                "warehouse.id",
                "many-to-one",
                "Every stock move happens in one warehouse",
            )],
        },
        EntityDef {
            name: "stock",
            label: "库存",
            description: "Derived stock view per item x warehouse: on_hand = sum(in) - sum(out). Read-only / 库存视图（派生，只读）",
            storage: "derived",
            fields: vec![
                field("sku", "string", true, "Item SKU"),
                field("name", "string", true, "Item name"),
                field("uom", "string", true, "Unit of measure"),
                field("warehouse_id", "string", true, "Warehouse id"),
                field("on_hand", "number", true, "Quantity on hand"),
                field("reorder_point", "number", true, "Low-stock threshold from the item"),
                field("below_reorder_point", "bool", true, "True when reorder_point > 0 and on_hand < reorder_point"),
            ],
            relations: vec![
                relation("stock.sku", "item.sku", "many-to-one", "Stock belongs to one item"),
                relation("stock.warehouse_id", "warehouse.id", "many-to-one", "Stock is in one warehouse"),
            ],
        },
        EntityDef {
            name: "stock_move",
            label: "库存流水",
            description: "Append-only stock ledger: every in/out movement / 库存流水（出入库台账）",
            storage: "stock_moves[]",
            fields: vec![
                field("id", "string", true, "Generated id, e.g. MOVE-00001"),
                field("sku", "string", true, "Item SKU"),
                field("warehouse_id", "string", true, "Warehouse id"),
                field("qty", "number", true, "Positive quantity"),
                field("direction", "string", true, "'in' or 'out'"),
                field("reference", "string", false, "Source document, e.g. SO-0001"),
                field("at", "string", true, "RFC 3339 timestamp"),
            ],
            relations: vec![
                relation("stock_move.sku", "item.sku", "many-to-one", "Item being moved"),
                relation("stock_move.warehouse_id", "warehouse.id", "many-to-one", "Warehouse of the move"),
            ],
        },
        EntityDef {
            name: "sales_order",
            label: "销售订单",
            description: "Sales order. Status flow: draft -> confirmed -> fulfilled, or cancelled. Confirming checks the customer credit limit; fulfilling deducts stock / 销售订单",
            storage: "sales_orders[]",
            fields: vec![
                field("id", "string", true, "Generated id, e.g. SO-0001"),
                field("customer_id", "string", true, "Customer id"),
                field("status", "string", true, "draft | confirmed | fulfilled | cancelled"),
                field("lines", "array", true, "Order lines: {sku, qty, unit_price, amount}"),
                field("total", "number", true, "Order total"),
                field("notes", "string", false, "Free-form notes"),
                field("created_at", "string", true, "RFC 3339 creation time"),
                field("confirmed_at", "string", false, "When the order was confirmed"),
                field("fulfilled_at", "string", false, "When the order was fulfilled"),
                field("cancelled_at", "string", false, "When the order was cancelled"),
            ],
            relations: vec![relation(
                "sales_order.customer_id",
                "customer.id",
                "many-to-one",
                "Customer that placed the order",
            )],
        },
    ]
}

/// Look up one entity by name (case-insensitive).
pub fn entity(name: &str) -> Option<EntityDef> {
    entities()
        .into_iter()
        .find(|e| e.name.eq_ignore_ascii_case(name.trim()))
}

/// Names + one-line descriptions, used in prompts and `list_entities`.
pub fn catalog_lines() -> Vec<String> {
    entities()
        .into_iter()
        .map(|e| format!("- {} ({}): {}", e.name, e.label, e.description))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entity_is_describable() {
        let all = entities();
        assert!(all.len() >= 6);
        for e in &all {
            assert!(!e.fields.is_empty(), "{} has no fields", e.name);
            assert!(entity(e.name).is_some());
        }
        assert!(entity("customer").is_some());
        assert!(entity("nope").is_none());
    }
}
