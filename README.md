# EvoERP：AI 原生开源 ERP（纯 Rust）

[![CI](https://github.com/balongtan888/evoerp/actions/workflows/ci.yml/badge.svg)](https://github.com/balongtan888/evoerp/actions/workflows/ci.yml)
[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.89%2B-orange.svg)](https://www.rust-lang.org/)

> EvoERP —— 纯 Rust 写的 AI 原生开源 ERP 底座：业务语义层 + AI 统一控制层。一个二进制 `evoerp` 同时提供 **命令行 CLI** 和 **MCP stdio 服务**，让 ChatGPT / Cursor / 豆包等 AI 助手看懂客户、物料、库存、销售订单，并通过受控操作安全地读写业务数据。

`evoerp` 是 EvoERP 的当前实现（v0.2）：不做“又一个 ERP 大而全”，只做 [docs/principles.md](docs/principles.md) 里说的那部分——**AI ERP 统一控制层 + ERP 业务语义层 + AI 业务编排层**，业务底座落在最小可运行闭环：客户 / 供应商 / 物料 / 仓库 / 库存流水 / 销售订单。

## 它解决什么问题

- **给 AI 一张业务地图（业务语义层）**：7 个实体（客户、供应商、物料、仓库、库存、库存流水、销售订单）都有机器可读的字段、类型、关系定义；`list_entities` / `describe_entity` 随问随答，AI 不用猜表名和字段。
- **受控的业务操作面（统一控制层）**：10 个标准操作（建客户、建供应商、建物料、建仓库、入库、出库、开销售单、确认、发货、取消）带 JSON Schema；MCP 里每个操作一个工具，另有 9 个只读查询工具（含聚合经营报表 `get_report`）和 `run_plan`，共 20 个工具。
- **可执行计划 Plan（业务编排层）**：把一句话变成 `{"actions":[...]}`；`run_plan` / `evoerp plan` 一次性校验、逐步执行，**任一步失败整单回滚**；`--dry-run` 可预演；`"$last"` 占位符自动取上一步返回的 id（开单 → 确认 → 发货不用手写 SO-0001）。
- **OpenAI 兼容模型接入**：`evoerp ask "..."` 用任意 OpenAI 兼容 `/chat/completions` 端点（OpenAI、LiteLLM、vLLM、Ollama……）把自然语言变成 Plan。
- **真业务规则**：订单状态机 draft → confirmed → fulfilled / cancelled；确认时查客户信用额度；发货时查库存、原子扣减并写库存流水；库存 = 流水汇总（append-only 台账）。
- **单文件、零外部服务、纯 Rust**：数据在一个 `evoerp.json` 里，原子写入（临时文件 + rename）；没有数据库、没有 Docker、没有 Python，跨 Linux / macOS / Windows。

## 安装

自行编译（需要 Rust 1.89+）：

```bash
git clone https://github.com/balongtan888/evoerp.git
cd evoerp
cargo build --release
./target/release/evoerp version
```

## 快速上手（CLI）

```bash
# 1. 初始化数据文件（默认当前目录 evoerp.json，可用 --data 指定）
evoerp init

# 2. 建客户与物料
evoerp customer add --name "深圳星河科技" --phone 13800000001 --credit-limit 50000
evoerp item add --sku SKU-CNC-01 --name "CNC 铝件 A" --unit-price 120 --reorder-point 10

# 3. 入库
evoerp stock in --sku SKU-CNC-01 --qty 50 --reference PO-0001

# 4. 开销售订单 → 确认 → 发货
evoerp order create --customer "深圳星河科技" --line SKU-CNC-01:5
evoerp order confirm SO-0001
evoerp order fulfill SO-0001

# 5. 看库存与业务概览
evoerp stock list
evoerp status
```

每条命令都支持全局 `--json` 输出；`evoerp describe` 打印业务语义模型。

### 用 Plan 一次性执行（示例）

`examples/demo_plan.json` 串起 建客户 → 建物料 → 入库 → 开单 → 确认 → 发货 六个动作：

```bash
evoerp plan examples/demo_plan.json --dry-run   # 预演
evoerp plan examples/demo_plan.json             # 执行
```

### 自然语言 → Plan（OpenAI 兼容模型）

```bash
export EVOERP_LLM_BASE_URL=https://api.openai.com/v1   # 或任何兼容端点
export EVOERP_LLM_API_KEY=sk-...
export EVOERP_LLM_MODEL=gpt-4o-mini

evoerp ask "给深圳星河科技开一张 5 个 SKU-CNC-01 的销售订单，确认并发出"        # 只预览
evoerp ask "给深圳星河科技开一张 5 个 SKU-CNC-01 的销售订单，确认并发出" --yes   # 真正执行
```

（`--dry-run` 与 `--yes` 同时给时 dry-run 优先。）

## MCP：让 AI 直接操作业务

`evoerp mcp` 是一个 stdio JSON-RPC 2.0 MCP 服务器（协议版本 2024-11-05 / 2025-03-26 / 2025-06-18）。在支持 MCP 的客户端中注册：

```json
{
  "mcpServers": {
    "evoerp": {
      "command": "evoerp",
      "args": ["mcp"]
    }
  }
}
```

工具共 20 个：`evoerp_status`、`get_report`、`list_entities`、`describe_entity`、`list_operations`、`list_customers`、`list_items`、`list_stock`、`list_orders`、10 个写操作（与 `list_operations` 同名同 Schema）、`run_plan`。详见 [docs/mcp.md](docs/mcp.md)。

## 项目结构

```
crates/
  evoerp-core/    业务语义层：领域模型、JSON 存储、业务规则、Plan 执行器
  evoerp-agent/   AI 业务编排层：语义驱动的 prompt + OpenAI 兼容 LLM 客户端
  evoerp-cli/     evoerp 二进制：clap CLI + MCP stdio server（src/mcp.rs）
docs/             原则、架构、语义、MCP、选型清单、路线图
examples/         示例 Plan（demo_plan.json）
scripts/          mcp_smoke.sh —— MCP 端到端冒烟测试（CI 用）
```

依赖方向：`evoerp-cli` → `evoerp-agent` → `evoerp-core`（core 不依赖网络或 agent）。

## 设计原则

见 [docs/principles.md](docs/principles.md)（《EvoERP 开源项目核心开发原则与技术约束》原文）。一句话：**Reuse First. Integrate Smartly. Innovate Where It Matters.**

## 路线图

v0.1 已实现：业务语义模型、JSON 单文件存储、客户/供应商/物料/仓库/库存/销售订单、10 个操作、Plan（原子执行 + dry-run + `$last`）、MCP 19 工具、`evoerp ask`。

v0.2 迭代中（当前）：新增 `evoerp report` 经营汇总（按客户/物料销售、已履约收入、未结订单金额、库存估值与低库存清单）与 MCP 工具 `get_report`（共 20 个工具）。采购订单与收货、发票与应收/应付、多仓库调拨、SQLite 存储后端、ERPNext/Frappe 适配层、CSV 导入导出等仍在路线图中。详见 [docs/roadmap.md](docs/roadmap.md)；组件选型见 [docs/selection.md](docs/selection.md)。

## 许可

采用 [MIT + NO CLAUDE License（MITNC-1.0）](LICENSE) —— MIT 风格授权，明确排除 Anthropic / Claude 及相关主体；属于源码可用（Source Available）协议，**不是 OSI 标准开源许可证**，也**不是 Non-Commercial 非商业协议**。

## 致谢

- [ERPNext / Frappe](https://github.com/frappe/erpnext) 与 [Odoo Community](https://github.com/odoo/odoo) 的 ERP 数据模型与业务语义
- [MCP](https://modelcontextprotocol.io) 协议
- 产品形态（纯 Rust + CLI + MCP 双入口）借鉴自作者的 [datielao-cad](https://github.com/balongtan888/datielao-cad)
