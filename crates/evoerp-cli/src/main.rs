//! `evoerp` — EvoERP command line interface.
//!
//! One binary provides both the CLI subcommands and the MCP stdio server
//! (`evoerp mcp`), so an AI agent and a human operator share the same
//! business rules and the same single-file database.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand};
use serde_json::json;

use evoerp_core::model::SalesOrder;
use evoerp_core::ops;
use evoerp_core::plan::{self, Plan, PlanReport};
use evoerp_core::semantics;
use evoerp_core::store::Store;

mod mcp;

#[derive(Parser, Debug)]
#[command(
    name = "evoerp",
    version,
    about = "EvoERP — AI-native open-source ERP (CLI + MCP stdio server)"
)]
struct Cli {
    /// Path to the EvoERP data file (JSON)
    #[arg(
        long,
        global = true,
        env = "EVOERP_DATA",
        default_value = "evoerp.json"
    )]
    data: PathBuf,

    /// Print machine-readable JSON
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Create the data file if it does not exist
    Init,
    /// Print the version
    Version,
    /// Business overview: counts, order status, open order value, low stock
    Status,
    /// Aggregated business report: sales by customer/item + inventory valuation
    Report,
    /// Show the business semantic model (all entities, or one)
    Describe { entity: Option<String> },
    /// Customers
    #[command(subcommand)]
    Customer(CustomerCmd),
    /// Suppliers
    #[command(subcommand)]
    Supplier(SupplierCmd),
    /// Items (SKUs)
    #[command(subcommand)]
    Item(ItemCmd),
    /// Warehouses
    #[command(subcommand)]
    Warehouse(WarehouseCmd),
    /// Stock in / out / list
    #[command(subcommand)]
    Stock(StockCmd),
    /// Sales orders
    #[command(subcommand)]
    Order(OrderCmd),
    /// Execute a JSON plan file (all-or-nothing)
    Plan {
        file: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Ask an OpenAI-compatible LLM to turn natural language into a plan
    Ask {
        text: String,
        #[arg(long)]
        dry_run: bool,
        /// Execute the plan (default is preview only)
        #[arg(long)]
        yes: bool,
    },
    /// Run the MCP stdio server
    Mcp,
}

#[derive(Subcommand, Debug)]
enum CustomerCmd {
    /// Add a customer
    Add {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        contact: String,
        #[arg(long, default_value = "")]
        email: String,
        #[arg(long, default_value = "")]
        phone: String,
        #[arg(long, default_value_t = 0.0)]
        credit_limit: f64,
    },
    /// List customers
    List,
}

#[derive(Subcommand, Debug)]
enum SupplierCmd {
    /// Add a supplier
    Add {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        contact: String,
        #[arg(long, default_value = "")]
        email: String,
        #[arg(long, default_value = "")]
        phone: String,
    },
    /// List suppliers
    List,
}

#[derive(Subcommand, Debug)]
enum ItemCmd {
    /// Add an item (SKU)
    Add {
        #[arg(long)]
        sku: String,
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "pcs")]
        uom: String,
        #[arg(long, default_value_t = 0.0)]
        unit_price: f64,
        #[arg(long, default_value_t = 0.0)]
        reorder_point: f64,
    },
    /// List items
    List,
}

#[derive(Subcommand, Debug)]
enum WarehouseCmd {
    /// Add a warehouse
    Add {
        #[arg(long)]
        name: String,
    },
    /// List warehouses
    List,
}

#[derive(Subcommand, Debug)]
enum StockCmd {
    /// Record stock coming in
    In {
        #[arg(long)]
        sku: String,
        #[arg(long)]
        qty: f64,
        #[arg(long)]
        warehouse: Option<String>,
        #[arg(long, default_value = "")]
        reference: String,
    },
    /// Record stock going out
    Out {
        #[arg(long)]
        sku: String,
        #[arg(long)]
        qty: f64,
        #[arg(long)]
        warehouse: Option<String>,
        #[arg(long, default_value = "")]
        reference: String,
    },
    /// Show stock levels (item x warehouse)
    List {
        #[arg(long)]
        sku: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum OrderCmd {
    /// Create a draft sales order
    Create {
        #[arg(long)]
        customer: String,
        /// Order line, repeatable: SKU:QTY[:PRICE]
        #[arg(long = "line", value_name = "SKU:QTY[:PRICE]")]
        lines: Vec<String>,
        #[arg(long, default_value = "")]
        notes: String,
    },
    /// List sales orders
    List {
        #[arg(long)]
        status: Option<String>,
    },
    /// Show one sales order
    Show { id: String },
    /// Confirm a draft order (credit-limit check)
    Confirm { id: String },
    /// Fulfil a confirmed order (ships stock)
    Fulfill { id: String },
    /// Cancel a draft or confirmed order
    Cancel { id: String },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let data = cli.data;
    let json_out = cli.json;
    match cli.cmd {
        Cmd::Version => {
            println!("evoerp {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Cmd::Mcp => mcp::serve(&data),
        Cmd::Init => {
            let store = Store::open(&data)?;
            store.save()?;
            println!("initialized {}", data.display());
            Ok(())
        }
        Cmd::Status => {
            let store = Store::open(&data)?;
            let summary = ops::business_summary(&store.db);
            if json_out {
                print_json(&summary)
            } else {
                print_summary(&data, &summary)
            }
        }
        Cmd::Report => {
            let store = Store::open(&data)?;
            let report = ops::business_report(&store.db);
            if json_out {
                print_json(&report)
            } else {
                print_business_report(&data, &report)
            }
        }
        Cmd::Describe { entity } => cmd_describe(entity, json_out),
        Cmd::Customer(cmd) => cmd_customer(&data, json_out, cmd),
        Cmd::Supplier(cmd) => cmd_supplier(&data, json_out, cmd),
        Cmd::Item(cmd) => cmd_item(&data, json_out, cmd),
        Cmd::Warehouse(cmd) => cmd_warehouse(&data, json_out, cmd),
        Cmd::Stock(cmd) => cmd_stock(&data, json_out, cmd),
        Cmd::Order(cmd) => cmd_order(&data, json_out, cmd),
        Cmd::Plan { file, dry_run } => cmd_plan(&data, json_out, &file, dry_run),
        Cmd::Ask { text, dry_run, yes } => cmd_ask(&data, json_out, &text, dry_run, yes),
    }
}

// ---------------------------------------------------------------------------
// Output helpers
// ---------------------------------------------------------------------------

fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn print_summary(data: &Path, s: &serde_json::Value) -> Result<()> {
    println!("EvoERP data file: {}", data.display());
    println!(
        "customers {} | suppliers {} | items {} | warehouses {} | stock moves {}",
        s["customers"], s["suppliers"], s["items"], s["warehouses"], s["stock_moves"]
    );
    println!(
        "sales orders: total {} | draft {} | confirmed {} | fulfilled {} | cancelled {}",
        s["sales_orders"]["total"],
        s["sales_orders"]["draft"],
        s["sales_orders"]["confirmed"],
        s["sales_orders"]["fulfilled"],
        s["sales_orders"]["cancelled"]
    );
    println!("open order value: {}", s["open_order_value"]);
    println!("below reorder point: {}", s["below_reorder_point"]);
    Ok(())
}

fn print_business_report(data: &Path, r: &serde_json::Value) -> Result<()> {
    let orders = &r["sales"]["orders"];
    println!("EvoERP business report — {}", data.display());
    println!(
        "orders: total {} | draft {} | confirmed {} | fulfilled {} | cancelled {}",
        orders["total"],
        orders["draft"],
        orders["confirmed"],
        orders["fulfilled"],
        orders["cancelled"]
    );
    println!(
        "fulfilled revenue: {} | open order value: {} | avg fulfilled order: {}",
        r["sales"]["fulfilled_revenue"],
        r["sales"]["open_order_value"],
        r["sales"]["average_fulfilled_order"]
    );
    println!("sales by customer:");
    if let Some(rows) = r["by_customer"].as_array() {
        if rows.is_empty() {
            println!("  (none)");
        }
        for row in rows {
            println!(
                "  {} {} — orders={} fulfilled_revenue={} open_value={}",
                row["customer_id"].as_str().unwrap_or(""),
                row["name"].as_str().unwrap_or(""),
                row["orders"],
                row["fulfilled_revenue"],
                row["open_order_value"]
            );
        }
    }
    println!("sales by item:");
    if let Some(rows) = r["by_item"].as_array() {
        if rows.is_empty() {
            println!("  (none)");
        }
        for row in rows {
            println!(
                "  {} {} — qty_sold={} revenue={}",
                row["sku"].as_str().unwrap_or(""),
                row["name"].as_str().unwrap_or(""),
                row["qty_sold"],
                row["revenue"]
            );
        }
    }
    println!(
        "inventory: on_hand={} value={} below_reorder_point={}",
        r["inventory"]["total_on_hand"],
        r["inventory"]["inventory_value"],
        r["inventory"]["below_reorder_point"]
    );
    Ok(())
}

fn print_order(o: &SalesOrder) {
    println!(
        "{}  customer={}  status={}  total={:.2}",
        o.id,
        o.customer_id,
        o.status.as_str(),
        o.total
    );
    for line in &o.lines {
        println!(
            "  - {} x {:.2} @ {:.2} = {:.2}",
            line.sku, line.qty, line.unit_price, line.amount
        );
    }
}

fn print_report(report: &PlanReport) {
    if report.dry_run {
        println!("(dry-run: nothing was written)");
    }
    for step in &report.steps {
        println!(
            "[{}] {} -> {}",
            step.step,
            step.op,
            serde_json::to_string(&step.result).unwrap_or_default()
        );
    }
}

// ---------------------------------------------------------------------------
// Subcommand implementations
// ---------------------------------------------------------------------------

fn cmd_describe(entity: Option<String>, json_out: bool) -> Result<()> {
    match entity {
        Some(name) => {
            let def = semantics::entity(&name).ok_or_else(|| {
                anyhow!("unknown entity '{name}' (run `evoerp describe` to list entities)")
            })?;
            print_json(&def)
        }
        None => {
            if json_out {
                let rows: Vec<_> = semantics::entities()
                    .into_iter()
                    .map(
                        |e| json!({"name": e.name, "label": e.label, "description": e.description}),
                    )
                    .collect();
                print_json(&rows)
            } else {
                for e in semantics::entities() {
                    println!("{:<14} {:<8} {}", e.name, e.label, e.description);
                }
                Ok(())
            }
        }
    }
}

fn cmd_customer(data: &Path, json_out: bool, cmd: CustomerCmd) -> Result<()> {
    let mut store = Store::open(data)?;
    match cmd {
        CustomerCmd::Add {
            name,
            contact,
            email,
            phone,
            credit_limit,
        } => {
            let c =
                ops::create_customer(&mut store.db, &name, &contact, &email, &phone, credit_limit)?;
            store.save()?;
            if json_out {
                print_json(&c)?;
            } else {
                println!("{}  {}", c.id, c.name);
            }
        }
        CustomerCmd::List => {
            if json_out {
                print_json(
                    &json!({"count": store.db.customers.len(), "customers": store.db.customers}),
                )?;
            } else if store.db.customers.is_empty() {
                println!("(no customers)");
            } else {
                for c in &store.db.customers {
                    println!(
                        "{}\t{}\t{}\tcredit_limit={}",
                        c.id,
                        c.name,
                        if c.phone.is_empty() { "-" } else { &c.phone },
                        c.credit_limit
                    );
                }
            }
        }
    }
    Ok(())
}

fn cmd_supplier(data: &Path, json_out: bool, cmd: SupplierCmd) -> Result<()> {
    let mut store = Store::open(data)?;
    match cmd {
        SupplierCmd::Add {
            name,
            contact,
            email,
            phone,
        } => {
            let s = ops::create_supplier(&mut store.db, &name, &contact, &email, &phone)?;
            store.save()?;
            if json_out {
                print_json(&s)?;
            } else {
                println!("{}  {}", s.id, s.name);
            }
        }
        SupplierCmd::List => {
            if json_out {
                print_json(
                    &json!({"count": store.db.suppliers.len(), "suppliers": store.db.suppliers}),
                )?;
            } else if store.db.suppliers.is_empty() {
                println!("(no suppliers)");
            } else {
                for s in &store.db.suppliers {
                    println!("{}\t{}", s.id, s.name);
                }
            }
        }
    }
    Ok(())
}

fn cmd_item(data: &Path, json_out: bool, cmd: ItemCmd) -> Result<()> {
    let mut store = Store::open(data)?;
    match cmd {
        ItemCmd::Add {
            sku,
            name,
            uom,
            unit_price,
            reorder_point,
        } => {
            let i = ops::create_item(&mut store.db, &sku, &name, &uom, unit_price, reorder_point)?;
            store.save()?;
            if json_out {
                print_json(&i)?;
            } else {
                println!(
                    "{}  {}  {}  unit_price={}",
                    i.id, i.sku, i.name, i.unit_price
                );
            }
        }
        ItemCmd::List => {
            if json_out {
                print_json(&json!({"count": store.db.items.len(), "items": store.db.items}))?;
            } else if store.db.items.is_empty() {
                println!("(no items)");
            } else {
                for i in &store.db.items {
                    println!(
                        "{}\t{}\t{}\t{}/{}\treorder={}",
                        i.id, i.sku, i.name, i.uom, i.unit_price, i.reorder_point
                    );
                }
            }
        }
    }
    Ok(())
}

fn cmd_warehouse(data: &Path, json_out: bool, cmd: WarehouseCmd) -> Result<()> {
    let mut store = Store::open(data)?;
    match cmd {
        WarehouseCmd::Add { name } => {
            let w = ops::create_warehouse(&mut store.db, &name)?;
            store.save()?;
            if json_out {
                print_json(&w)?;
            } else {
                println!("{}  {}", w.id, w.name);
            }
        }
        WarehouseCmd::List => {
            if json_out {
                print_json(
                    &json!({"count": store.db.warehouses.len(), "warehouses": store.db.warehouses}),
                )?;
            } else if store.db.warehouses.is_empty() {
                println!("(no warehouses)");
            } else {
                for w in &store.db.warehouses {
                    println!("{}\t{}", w.id, w.name);
                }
            }
        }
    }
    Ok(())
}

fn cmd_stock(data: &Path, json_out: bool, cmd: StockCmd) -> Result<()> {
    let mut store = Store::open(data)?;
    match cmd {
        StockCmd::In {
            sku,
            qty,
            warehouse,
            reference,
        } => {
            let mv = ops::stock_in(&mut store.db, &sku, warehouse.as_deref(), qty, &reference)?;
            store.save()?;
            if json_out {
                print_json(&mv)?;
            } else {
                println!(
                    "{}  in {} x {} -> {}",
                    mv.id, mv.sku, mv.qty, mv.warehouse_id
                );
            }
        }
        StockCmd::Out {
            sku,
            qty,
            warehouse,
            reference,
        } => {
            let mv = ops::stock_out(&mut store.db, &sku, warehouse.as_deref(), qty, &reference)?;
            store.save()?;
            if json_out {
                print_json(&mv)?;
            } else {
                println!(
                    "{}  out {} x {} <- {}",
                    mv.id, mv.sku, mv.qty, mv.warehouse_id
                );
            }
        }
        StockCmd::List { sku } => {
            let mut levels = ops::stock_levels(&store.db);
            if let Some(s) = &sku {
                levels.retain(|l| l.sku.eq_ignore_ascii_case(s));
            }
            if json_out {
                print_json(&json!({"count": levels.len(), "stock": levels}))?;
            } else if levels.is_empty() {
                println!("(no stock records)");
            } else {
                for l in &levels {
                    println!(
                        "{}\t{}\t{}\t{:.2} {}{}",
                        l.sku,
                        l.name,
                        l.warehouse_id,
                        l.on_hand,
                        l.uom,
                        if l.below_reorder_point { "  (LOW)" } else { "" }
                    );
                }
            }
        }
    }
    Ok(())
}

fn parse_order_lines(lines: &[String]) -> Result<Vec<ops::OrderLineInput>> {
    if lines.is_empty() {
        return Err(anyhow!("at least one --line SKU:QTY[:PRICE] is required"));
    }
    let mut out = Vec::with_capacity(lines.len());
    for raw in lines {
        let parts: Vec<&str> = raw.split(':').collect();
        if parts.len() < 2 || parts.len() > 3 {
            return Err(anyhow!("invalid --line '{raw}', expected SKU:QTY[:PRICE]"));
        }
        let sku = parts[0].trim().to_string();
        let qty: f64 = parts[1]
            .trim()
            .parse()
            .with_context(|| format!("invalid qty in --line '{raw}'"))?;
        let unit_price = match parts.get(2) {
            Some(p) => Some(
                p.trim()
                    .parse::<f64>()
                    .with_context(|| format!("invalid price in --line '{raw}'"))?,
            ),
            None => None,
        };
        out.push((sku, qty, unit_price));
    }
    Ok(out)
}

fn cmd_order(data: &Path, json_out: bool, cmd: OrderCmd) -> Result<()> {
    let mut store = Store::open(data)?;
    match cmd {
        OrderCmd::Create {
            customer,
            lines,
            notes,
        } => {
            let parsed = parse_order_lines(&lines)?;
            let order = ops::create_sales_order(&mut store.db, &customer, &parsed, &notes)?;
            store.save()?;
            if json_out {
                print_json(&order)?;
            } else {
                print_order(&order);
            }
        }
        OrderCmd::List { status } => {
            let mut orders: Vec<&SalesOrder> = store.db.sales_orders.iter().collect();
            if let Some(s) = &status {
                let want = s.to_lowercase();
                orders.retain(|o| o.status.as_str() == want);
            }
            if json_out {
                print_json(&json!({"count": orders.len(), "sales_orders": orders}))?;
            } else if orders.is_empty() {
                println!("(no sales orders)");
            } else {
                for o in &orders {
                    print_order(o);
                }
            }
        }
        OrderCmd::Show { id } => {
            let order = store
                .db
                .sales_orders
                .iter()
                .find(|o| o.id.eq_ignore_ascii_case(&id))
                .ok_or_else(|| anyhow!("sales order '{id}' not found"))?;
            if json_out {
                print_json(order)?;
            } else {
                print_order(order);
            }
        }
        OrderCmd::Confirm { id } => {
            let order = ops::confirm_sales_order(&mut store.db, &id)?;
            store.save()?;
            if json_out {
                print_json(&order)?;
            } else {
                println!("{} -> {}", order.id, order.status.as_str());
            }
        }
        OrderCmd::Fulfill { id } => {
            let order = ops::fulfill_sales_order(&mut store.db, &id)?;
            store.save()?;
            if json_out {
                print_json(&order)?;
            } else {
                println!("{} -> {}", order.id, order.status.as_str());
            }
        }
        OrderCmd::Cancel { id } => {
            let order = ops::cancel_sales_order(&mut store.db, &id)?;
            store.save()?;
            if json_out {
                print_json(&order)?;
            } else {
                println!("{} -> {}", order.id, order.status.as_str());
            }
        }
    }
    Ok(())
}

fn cmd_plan(data: &Path, json_out: bool, file: &Path, dry_run: bool) -> Result<()> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("cannot read plan file {}", file.display()))?;
    let plan: Plan = serde_json::from_str(&text)
        .with_context(|| format!("invalid plan JSON in {}", file.display()))?;
    let mut store = Store::open(data)?;
    let report = plan::execute_plan(&mut store.db, &plan, dry_run)?;
    if !dry_run {
        store.save()?;
    }
    if json_out {
        print_json(&report)
    } else {
        print_report(&report);
        Ok(())
    }
}

fn cmd_ask(data: &Path, json_out: bool, text: &str, dry_run: bool, yes: bool) -> Result<()> {
    let cfg = evoerp_agent::llm::LlmConfig::from_env().ok_or_else(|| {
        anyhow!(
            "set EVOERP_LLM_BASE_URL and EVOERP_LLM_MODEL (and EVOERP_LLM_API_KEY if the endpoint needs it)"
        )
    })?;
    let plan = evoerp_agent::llm::plan(&cfg, text)?;
    if json_out {
        print_json(&plan)?;
    } else {
        println!("--- plan ---");
        println!("{}", serde_json::to_string_pretty(&plan)?);
    }
    if plan.actions.is_empty() {
        println!("(empty plan — nothing to execute)");
        return Ok(());
    }
    let execute = yes && !dry_run;
    let mut store = Store::open(data)?;
    let report = plan::execute_plan(&mut store.db, &plan, !execute)?;
    if execute {
        store.save()?;
    }
    if json_out {
        print_json(&report)
    } else {
        print_report(&report);
        Ok(())
    }
}
