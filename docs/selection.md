# EvoERP 开源技术组件选型清单 v0.1

- 状态：初稿 · 2026-12-27
- 依据：`docs/principles.md` 第 7 节「开发执行要求」
- 说明：许可证与维护状态按 2026-12 上游公开资料核对，链接附在条目后；
  标「待验证」的条目尚未做逐项实测（接口兼容性、性能、社区响应）。

## 0. 结论速览

1. **基础 ERP 选型是全局前置项**：候选的许可证直接决定 EvoERP 主项目
   许可证能怎么选（§1）。v0.1 的做法是**不 fork 任何 GPL ERP**——先用
   纯 Rust 写 AI 控制层 + 业务语义层 + 编排层，自有代码许可证为
   MITNC-1.0（MIT + NO CLAUDE，见 LICENSE），与上游无派生关系。
2. 候选名单里有一批「不是 OSI 开源 / 已过期 / 已进维护模式」的项目
   （§2），按 `principles.md` 的「开源优先」标准要先隔离，不能当开源组件用。
3. v0.1 实际依赖 7 个 Rust crate，全部 MIT / Apache-2.0 双许可（§3）。
4. v0.2 之后的候选（工作流、数据、低代码、测试运维）列在 §4，逐项选型
   在动手前完成「至少两方案对比 + 许可证检查 + 活跃度检查」（§5 流程）。

## 1. 基础 ERP 候选（前置决策）

| 项目 | 许可证 | 技术栈 | 对 EvoERP 的影响 |
| --- | --- | --- | --- |
| ERPNext / Frappe | ERPNext GPL-3.0；Frappe Framework MIT | Python / MariaDB | 基于 ERPNext 二次开发并分发 ⇒ 主项目须 GPL-3.0 兼容；只借鉴数据模型则无传染 |
| Odoo Community | LGPL-3.0 | Python / PostgreSQL | 允许写闭源模块，商业化最友好；Community 缺少完整会计/Studio 等（Enterprise 专有） |
| Apache OFBiz | Apache-2.0 | Java | 最宽松；社区与生态相对弱 |
| Dolibarr | GPL-3.0-or-later | PHP | 强 copyleft |
| Tryton | GPL-3.0-or-later | Python / PostgreSQL | 强 copyleft |

参考：
<https://opsmavix.com/blog/open-source-erp/> ·
<https://www.lafabriquedunet.fr/logiciels/gestion/erp/erp-open-source> ·
<https://www.metageeks.tech/insights/open-source-erp-india> ·
<https://syncbricks.com/10-best-open-source-low-code-platforms-enterprise-businesses/>

**待拍板的三道题**（答完五选一即可收敛）：

1. EvoERP 要不要允许闭源商业版 / SaaS？
2. 是否允许第三方闭源插件（影响 LGPL / Apache 选项）？
3. 团队愿不愿意继承 GPL-3.0（影响 ERPNext / Dolibarr / Tryton）？

v0.1 的决策：**暂不绑定任何基础 ERP**，`evoerp` 自有的语义层 / 操作层 /
Plan 格式保持独立；未来对接 ERPNext/Odoo 走适配层，而不是 fork。

## 2. 许可证红旗（已核实）

| 候选 | 事实 | 处理建议 |
| --- | --- | --- |
| n8n | Sustainable Use License（fair-code），**不是 OSI 开源**；仅限内部业务或非商业使用，不能对外提供商用工作流服务 | 不列入「开源」组件；可用作本地工具但不得嵌入分发 |
| Dify | 修改版 Apache 2.0 + 附加条件（多租户、Logo 限制） | 若使用需法务逐条核对附加条款 |
| Camunda | Camunda 7 CE（Apache-2.0）已于 2025-10-14 EOL，7.24 为最后版本、仓库归档；Camunda 8 是 Camunda License 1.0（源码可用，非商业/生产需授权） | 7 CE 不再选；8 不属于开源组件 |
| Redis | 7.4 起改 RSALv2 / SSPLv1；Redis 8 起增加 AGPLv3 选项；BSD 平替是 Linux Foundation 的 Valkey（BSD-3） | 如需 BSD 语义，选 Valkey |
| AutoGen | 已进入维护模式，官方引导新用户迁 Microsoft Agent Framework；仓库元数据 CC-BY-4.0，代码实际是 MIT（LICENSE-CODE），文档 CC-BY-4.0 | 不选；新项目看 Microsoft Agent Framework |
| ToolJet / Budibase / Appsmith | ToolJet AGPL-3.0；Budibase GPLv3（Pro 包 BSL）；Appsmith Apache-2.0 | 想让主项目保持宽松许可 ⇒ 优先 Appsmith / 隔离使用 |
| Grafana | AGPL-3.0（自 v8 起） | 若嵌入分发需按 AGPL 处理（待验证具体版本条款） |

参考：
<https://docs.n8n.io/sustainable-use-license/> ·
<https://www.sim.ai/library/apache-2-0-vs-fair-code> ·
<https://school.viton13.com/library/open-source-automation-and-ai-assistants> ·
<https://agents-oss.com/blog/not-all-open-source/> ·
<https://camunda.com/blog/2025/02/migrating-solutions-camunda-7-camunda-8-strategy-update/> ·
<https://www.workflowbuilder.io/blog/open-source-workflow-engine-stack-map> ·
<https://redis.io/legal/licenses/> ·
<https://revisit.tech/blog/redis-valkey-dragonfly-revisit-the-choice/> ·
<https://www.shriramitventures.com/repositories/microsoft/autogen> ·
<https://www.aipotluck.org/product/autogen> ·
<https://syncbricks.com/10-best-open-source-low-code-platforms-enterprise-businesses/>

## 3. v0.1 实际依赖（已选）

| crate | 版本 | 许可证 | 用途 |
| --- | --- | --- | --- |
| `serde` / `serde_json` | 1.x | MIT OR Apache-2.0 | 模型、Plan、MCP 消息的 JSON 序列化 |
| `clap` | 4.x | MIT OR Apache-2.0 | CLI 解析（derive + env） |
| `anyhow` | 1.x | MIT OR Apache-2.0 | CLI 错误上下文 |
| `thiserror` | 2.x | MIT OR Apache-2.0 | core 的 `EvoError` |
| `chrono` | 0.4.x | MIT OR Apache-2.0 | RFC 3339 时间戳（仅 clock） |
| `ureq` | 3.x | MIT OR Apache-2.0 | OpenAI 兼容端点 HTTPS（rustls，无 C） |

全部为 OSI 认可的宽松许可（MIT / Apache-2.0），各依赖保留各自许可证；无 GPL / AGPL 传递依赖。

## 4. v0.2 之后待选（尚未拍板）

| 领域 | 候选（来自 principles.md §3） | 备注 |
| --- | --- | --- |
| AI Agent 框架 | LangGraph、CrewAI、LlamaIndex、Dify、n8n | 先去 §2 红旗；只选一层，不叠加 |
| 模型接入 | LiteLLM、Ollama、vLLM、Hugging Face、OpenAI 兼容 API | `evoerp-agent` 已按 OpenAI 兼容 API 抽象，可直接对接 LiteLLM |
| 工作流 | n8n、Flowable、Temporal、Camunda（开源版）、Airflow | 区分审批工作流 / 长任务 / 数据管道；Camunda 7 CE 已 EOL |
| 数据 | PostgreSQL、Redis / Valkey、pgvector、Kafka、RabbitMQ、Debezium | v0.2 先 SQLite 存储后端 |
| 低代码 / UI | Appsmith、Budibase、ToolJet、Formily、Vue 生态 | Appsmith Apache-2.0 最省心 |
| 测试运维 | Playwright、JUnit、pytest、Docker、K8s、Prometheus、Grafana、OpenTelemetry、GitHub Actions | GitHub Actions 已用（CI） |

## 5. 选型流程（每个新组件必须走完，来自 principles.md §7）

1. 搜索是否存在成熟开源实现。
2. 对比至少两个可行方案（若只有一个候选，说明原因）。
3. 检查许可证（含传递依赖）。
4. 检查维护活跃度（近 6 个月发版、维护者数量、issue 响应）。
5. 检查技术兼容性（接口、语言、数据模型）。
6. 判断：直接集成 / 二次开发 / 自主开发。
7. 在本文件记录选择理由与替代方案。

## 6. 待办

- [ ] 基础 ERP 三道拍板题（§1）
- [ ] 核实 Grafana、LangGraph、CrewAI、LlamaIndex、LiteLLM、Temporal、
      Flowable、Airflow 的当前许可证与活跃度（待验证）
- [ ] 给 v0.2 的采购/发票/多仓库候选做两方案对比
