use crate::error::{EvoError, Result};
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
    /// Raise ID counters to at least the highest numeric suffix already
    /// present in the loaded rows. Imported or hand-edited databases may omit
    /// `seq`; without this repair the next allocation would reuse an existing
    /// ID and make lookups/updates hit the wrong record.
    pub fn reconcile_seq(&mut self) {
        fn max_suffix<'a>(ids: impl Iterator<Item = &'a str>, prefix: &str) -> u64 {
            ids.filter_map(|id| id.strip_prefix(prefix))
                .filter_map(|suffix| suffix.parse::<u64>().ok())
                .max()
                .unwrap_or(0)
        }
        let customer = max_suffix(self.customers.iter().map(|x| x.id.as_str()), "CUST-");
        let supplier = max_suffix(self.suppliers.iter().map(|x| x.id.as_str()), "SUP-");
        let item = max_suffix(self.items.iter().map(|x| x.id.as_str()), "ITEM-");
        let warehouse = max_suffix(self.warehouses.iter().map(|x| x.id.as_str()), "WH-");
        let stock_move = max_suffix(self.stock_moves.iter().map(|x| x.id.as_str()), "MOVE-");
        let sales_order = max_suffix(self.sales_orders.iter().map(|x| x.id.as_str()), "SO-");
        self.seq.customer = self.seq.customer.max(customer);
        self.seq.supplier = self.seq.supplier.max(supplier);
        self.seq.item = self.seq.item.max(item);
        self.seq.warehouse = self.seq.warehouse.max(warehouse);
        self.seq.stock_move = self.seq.stock_move.max(stock_move);
        self.seq.sales_order = self.seq.sales_order.max(sales_order);
    }

    fn next_id(counter: &mut u64, prefix: &str, width: usize) -> Result<String> {
        let next = counter.checked_add(1).ok_or_else(|| {
            EvoError::Conflict(format!("{prefix} id sequence exhausted at u64::MAX"))
        })?;
        *counter = next;
        Ok(format!("{prefix}{next:0width$}"))
    }

    pub fn alloc_customer_id(&mut self) -> Result<String> {
        Self::next_id(&mut self.seq.customer, "CUST-", 4)
    }

    pub fn alloc_supplier_id(&mut self) -> Result<String> {
        Self::next_id(&mut self.seq.supplier, "SUP-", 4)
    }

    pub fn alloc_item_id(&mut self) -> Result<String> {
        Self::next_id(&mut self.seq.item, "ITEM-", 4)
    }

    pub fn alloc_warehouse_id(&mut self) -> Result<String> {
        Self::next_id(&mut self.seq.warehouse, "WH-", 4)
    }

    pub fn alloc_stock_move_id(&mut self) -> Result<String> {
        Self::next_id(&mut self.seq.stock_move, "MOVE-", 5)
    }

    pub fn alloc_sales_order_id(&mut self) -> Result<String> {
        Self::next_id(&mut self.seq.sales_order, "SO-", 4)
    }
}
