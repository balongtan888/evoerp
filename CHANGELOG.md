# Changelog

All notable changes to EvoERP are recorded here. Format follows
[Keep a Changelog](https://keepachangelog.com/); versioning is SemVer.

## [0.18.0] - 2027-01-02

### Added
- MCP 新增只读工具 `list_suppliers`（返回 `count` 与 `suppliers`）和 `list_warehouses`（返回 `count` 与 `warehouses`），同步登记到 `tool_defs()`，便于外部代理直接盘点供应商与仓库；新增 MCP 回归测试。

## [0.17.0] - 2027-01-01

### Fixed
- LLM 计划解析改为用括号栈记录每个未闭合 `{`，遇到 `}` 时逐层尝试解析完整 `Plan`，修复说明文字中夹带未闭合 `{` 时后续合法计划被吞掉的问题；新增回归测试。
- `LlmConfig::from_env` 统一去除 `EVOERP_LLM_BASE_URL`、`EVOERP_LLM_MODEL`、`EVOERP_LLM_API_KEY` 首尾空白，修复环境变量带空格时请求 URL/模型名非法的问题；新增回归测试。

## [0.16.0] - 2026-12-30

### Fixed
- 销售报表 `business_report` 的物料索引改为大小写不敏感并保留首个物料，修复导入/手工编辑数据中仅大小写不同的订单行 SKU 查不到物料名称、以及库存估值因同一 SKU 大小写变体映射不稳定而取错单价的问题；新增导入重复 SKU 与大小写变体订单行回归测试。
- 销售订单创建按大小写不敏感 SKU 解析默认单价时改为首个物料优先，与 `find_item`/库存查询保持一致，避免导入数据库中的大小写重复 SKU 让后一条记录覆盖价格；新增回归测试。

## [0.15.0] - 2026-12-30

### Fixed
- ID 分配器 `alloc_*_id` 改用 `checked_add` 并在 `u64::MAX` 耗尽时返回 `Conflict`，修复 debug 溢出 panic、release 回绕生成重复 ID；`fulfill_sales_order` 先预留全部出库单号再写入，耗尽时不产生半履约库存流水或重复 ID；`default_warehouse` 改为可失败返回；新增加固耗尽、导入最大后缀与部分出库原子性回归测试。
- MCP 服务器把 stdin/stdout 处理抽为 `serve_io`；仅缺少 `id` 成员的请求按 JSON-RPC 通知静默处理，`"id": null` 请求正常返回带 `id: null` 的响应，不再被误当通知丢弃；新增回归测试。

## [0.14.0] - 2026-12-29

### Fixed
- MCP `run_plan` 的 `dry_run` 改为严格布尔校验，字符串 `"true"` 等非布尔值直接报错，防止错误参数触发真实写入；新增 MCP 回归测试。
- `confirm_sales_order` 在信用额度判断前校验 `credit_limit` 为有限且非负数，拒绝负数、NaN 或 Infinity 客户绕过或扰乱信用检查；新增回归测试。

## [0.13.0] - 2026-12-29

### Fixed
- 库存入库、出库与销售履约增加非有限总量防护：入库拒绝会让现有库存溢出为非有限数的操作，出库拒绝在损坏账本上以无穷大库存放行，销售履约拒绝多行需求合计溢出或现有库存非有限；新增回归测试。

## [0.12.0] - 2026-12-29

### Fixed
- `create_sales_order` 对合计金额舍入后的结果做有限性校验，拒绝大额合法行汇总后在乘 100 舍入阶段溢出为无穷大的订单；新增溢出回归测试。
- `confirm_sales_order` 在确认前校验订单总额有限与非负、引用客户存在且未结金额求和有限，避免缺失客户静默跳过信用检查或非法金额进入确认流程；新增回归测试。

## [0.11.0] - 2026-12-29

### Fixed
- `fulfill_sales_order` 按 SKU 大小写不敏感聚合订单行需求，修复同一 SKU 的 `SKU-001` 与 `sku-001` 两行分别通过库存检查、合并出库后导致库存透支为负的问题；新增大小写混合 SKU 回归测试。
- `fulfill_sales_order` 在出库前校验订单行数量必须为有限正数，拒绝导入或手工篡改数据库中的零/负数量行，避免负数出库反向增加库存；新增非法数量回归测试。

## [0.10.0] - 2026-12-29

### Fixed
- `Store::open` 载入后按已有实体 ID 的最大数字后缀上调 `seq` 计数，修复导入或手工编辑数据库缺少/偏小 `seq` 时新生成的 `CUST-*`、`ITEM-*`、`SO-*` 等 ID 与旧记录冲突的问题；新增序号修复回归测试。
- `Store::save` 使用 `create_new` 创建临时文件避免跟随预置符号链接，Unix 下保留既有数据库权限位、新数据库默认 `0600`，并在写入失败时清理临时文件；新增权限回归测试。

## [0.9.0] - 2026-12-29

### Fixed
- 创建销售订单时校验行金额与订单总额的有限性：数量与单价乘积溢出、`round2` 舍入溢出或总额累加溢出均返回验证错误，不再产生 `Infinity` 金额并在 JSON 中退化为 `null`；新增溢出回归测试。

## [0.8.0] - 2026-12-29

### Fixed
- 计划执行器可选字符串参数改为严格类型校验：`contact`、`email`、`phone`、`uom`、`warehouse`、`reference`、`notes` 等传入数字/数组等错误类型时返回 `argument '...' must be a string`，不再静默当作缺省值丢弃；显式 `null`/缺省保持默认；补充回归测试。

## [0.7.0] - 2026-12-29

### Fixed
- `create_sales_order` 不再把非法类型的行级 `unit_price` 静默降级为默认单价：非数字（如 `"not-a-number"`）返回明确的校验错误，显式 `null`/缺省仍使用物料默认价，数字字符串保持兼容；补充回归测试。

## [0.6.0] - 2026-12-29

### Fixed
- `plan_from_text` 改为在字符串/转义感知下扫描成对的顶层 `{...}` JSON 对象，兼容前后说明文字里夹带 `{}` 花括号的情况，不再被旧的 first-`{`..last-`}` 切片误伤；补充回归测试。

## [0.5.0] - 2026-12-29

### Changed
- `business_report` 客户与物料排行改为先按类型化元组排序再序列化 JSON，避免比较器中反复索引 `serde_json::Value`。
- `Store::save` 在 Unix 重命名成功后 best-effort fsync 父目录，提升崩溃后的重命名持久性。

## [0.4.0] - 2026-12-29

### Changed
- `stock_levels` 使用嵌套 HashMap 并预计算仓库小写键，消除 item×warehouse 循环里的字符串分配与键构造；复杂度保持 O(moves + items×warehouses)。
- `fulfill_sales_order` 用 HashMap 聚合订单行需求并一次性汇总库存，去掉 O(lines²) 与逐 SKU 扫描流水。
- `create_sales_order` 预建 SKU 索引，按行查物料从 O(lines×items) 降为 O(items+lines)。

### Fixed
- `Store::save` 仅在 Windows 上走删除后重命名的兜底，Unix 重命名失败不再误删原数据库；临时文件名加原子序号避免并发覆盖。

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
