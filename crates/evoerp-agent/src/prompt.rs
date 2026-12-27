//! Prompt construction for the EvoERP planner.

use evoerp_core::plan::op_specs;
use evoerp_core::semantics;

/// The system prompt sent to the LLM. It is generated from the same
/// `op_specs()` and `semantics::entities()` that back the MCP tools, so the
/// prompt and the executable capability surface can never drift apart.
pub fn system_prompt() -> String {
    let mut out = String::new();
    out.push_str(
        "You are the EvoERP business orchestration planner.\n\
You convert a user's natural-language business request into an EvoERP Plan: \
a JSON object with an `actions` array. Each action is {\"op\": \"<name>\", \"args\": {...}}.\n\n",
    );

    out.push_str("## Operations (use only these op names)\n\n");
    for spec in op_specs() {
        out.push_str(&format!("### {}\n{}\n", spec.name, spec.summary));
        out.push_str(&format!(
            "args schema: {}\n\n",
            serde_json::to_string(&spec.args).unwrap_or_else(|_| "{}".to_string())
        ));
    }

    out.push_str("## Business entities\n");
    for line in semantics::catalog_lines() {
        out.push_str(&line);
        out.push('\n');
    }

    out.push_str("\n## Output rules\n");
    out.push_str("- Reply with ONE JSON object only: no prose, no markdown fences.\n");
    out.push_str("- Shape: {\"title\": \"<short summary>\", \"actions\": [{\"op\": \"...\", \"args\": {...}}]}\n");
    out.push_str(
        "- Use only the ops listed above, with only the arguments in their JSON Schemas.\n",
    );
    out.push_str("- Refer to customers by name (or CUST-xxxx when the user gave an id); refer to orders by order_id (e.g. SO-0001).\n");
    out.push_str("- To use the id returned by the previous action (e.g. the order id after create_sales_order), put the exact string \"$last\" in that argument: {\"op\": \"confirm_sales_order\", \"args\": {\"order_id\": \"$last\"}}.\n");
    out.push_str("- Never invent SKUs, order ids, or other data the user did not provide.\n");
    out.push_str("- Order matters: create master data before referencing it; a sales order runs create_sales_order -> confirm_sales_order -> fulfill_sales_order.\n");
    out.push_str("- Keep the plan minimal: only the actions needed to fulfil the request.\n");
    out.push_str("- If the request cannot be done with the operations above, reply with {\"title\": \"<why>\", \"actions\": []}.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_mentions_every_op_and_entity() {
        let p = system_prompt();
        for spec in op_specs() {
            assert!(p.contains(spec.name), "prompt misses op {}", spec.name);
        }
        for entity in semantics::entities() {
            assert!(
                p.contains(entity.name),
                "prompt misses entity {}",
                entity.name
            );
        }
        assert!(p.contains("actions"));
    }
}
