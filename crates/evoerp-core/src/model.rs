use serde::{Deserialize, Serialize};

/// Version of the on-disk database document (`evoerp.json`).
pub const SCHEMA_VERSION: u32 = 1;

/// The whole EvoERP database. Kept as one JSON document in v0.1 so that a
/// single file can be copied, diffed and version-controlled.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Database {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub seq: Seq,
    #[serde(default)]
    pub customers: Vec<Customer>,
    #[serde(default)]
    pub suppliers: Vec<Supplier>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub warehouses: Vec<Warehouse>,
    #[serde(default)]
    pub stock_moves: Vec<StockMove>,
    #[serde(default)]
    pub sales_orders: Vec<SalesOrder>,
}

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

impl Default for Database {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            seq: Seq::default(),
            customers: Vec::new(),
            suppliers: Vec::new(),
            items: Vec::new(),
            warehouses: Vec::new(),
            stock_moves: Vec::new(),
            sales_orders: Vec::new(),
        }
    }
}

/// Monotonic counters used to allocate human-readable ids.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Seq {
    #[serde(default)]
    pub customer: u64,
    #[serde(default)]
    pub supplier: u64,
    #[serde(default)]
    pub item: u64,
    #[serde(default)]
    pub warehouse: u64,
    #[serde(default)]
    pub stock_move: u64,
    #[serde(default)]
    pub sales_order: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Customer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    /// 0 means "no credit limit configured".
    #[serde(default)]
    pub credit_limit: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Supplier {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub sku: String,
    pub name: String,
    #[serde(default = "default_uom")]
    pub uom: String,
    #[serde(default)]
    pub unit_price: f64,
    #[serde(default)]
    pub reorder_point: f64,
    pub created_at: String,
}

fn default_uom() -> String {
    "pcs".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Warehouse {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveDirection {
    In,
    Out,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockMove {
    pub id: String,
    pub sku: String,
    pub warehouse_id: String,
    /// Always positive; `direction` carries the sign.
    pub qty: f64,
    pub direction: MoveDirection,
    #[serde(default)]
    pub reference: String,
    pub at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrderStatus {
    Draft,
    Confirmed,
    Fulfilled,
    Cancelled,
}

impl OrderStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            OrderStatus::Draft => "draft",
            OrderStatus::Confirmed => "confirmed",
            OrderStatus::Fulfilled => "fulfilled",
            OrderStatus::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderLine {
    pub sku: String,
    pub qty: f64,
    pub unit_price: f64,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesOrder {
    pub id: String,
    pub customer_id: String,
    pub status: OrderStatus,
    #[serde(default)]
    pub lines: Vec<OrderLine>,
    #[serde(default)]
    pub total: f64,
    #[serde(default)]
    pub notes: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fulfilled_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancelled_at: Option<String>,
}

/// Derived stock view: on-hand quantity of one item in one warehouse.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockLevel {
    pub sku: String,
    pub name: String,
    pub uom: String,
    pub warehouse_id: String,
    pub on_hand: f64,
    pub reorder_point: f64,
    pub below_reorder_point: bool,
}

/// Current UTC time as an RFC 3339 string, e.g. `2026-12-27T14:30:00Z`.
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl Database {
    pub fn alloc_customer_id(&mut self) -> String {
        self.seq.customer += 1;
        format!("CUST-{:04}", self.seq.customer)
    }

    pub fn alloc_supplier_id(&mut self) -> String {
        self.seq.supplier += 1;
        format!("SUP-{:04}", self.seq.supplier)
    }

    pub fn alloc_item_id(&mut self) -> String {
        self.seq.item += 1;
        format!("ITEM-{:04}", self.seq.item)
    }

    pub fn alloc_warehouse_id(&mut self) -> String {
        self.seq.warehouse += 1;
        format!("WH-{:04}", self.seq.warehouse)
    }

    pub fn alloc_stock_move_id(&mut self) -> String {
        self.seq.stock_move += 1;
        format!("MOVE-{:05}", self.seq.stock_move)
    }

    pub fn alloc_sales_order_id(&mut self) -> String {
        self.seq.sales_order += 1;
        format!("SO-{:04}", self.seq.sales_order)
    }
}
