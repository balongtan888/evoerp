//! OpenAI-compatible chat-completions client for the EvoERP planner.
//!
//! Works with any endpoint that implements `POST {base_url}/chat/completions`
//! (OpenAI, LiteLLM, vLLM, Ollama's OpenAI shim, DeepSeek, ...).

use std::time::Duration;

use serde_json::{json, Value};

use evoerp_core::error::{EvoError, Result};
use evoerp_core::plan::Plan;

use crate::prompt;

/// LLM endpoint configuration, read from the environment:
/// `EVOERP_LLM_BASE_URL` (e.g. `https://api.openai.com/v1`),
/// `EVOERP_LLM_MODEL`, and optional `EVOERP_LLM_API_KEY`.
#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl LlmConfig {
    pub fn from_env() -> Option<Self> {
        let base_url = std::env::var("EVOERP_LLM_BASE_URL").ok()?;
        let model = std::env::var("EVOERP_LLM_MODEL").ok()?;
        let base_url = base_url.trim().to_string();
        let model = model.trim().to_string();
        if base_url.is_empty() || model.is_empty() {
            return None;
        }
        let api_key = std::env::var("EVOERP_LLM_API_KEY")
            .unwrap_or_default()
            .trim()
            .to_string();
        Some(Self {
            base_url,
            api_key,
            model,
        })
    }
}

/// Ask the model for a plan and parse it.
pub fn plan(cfg: &LlmConfig, user_text: &str) -> Result<Plan> {
    let content = chat(cfg, user_text, true)?;
    plan_from_text(&content)
}

fn chat(cfg: &LlmConfig, user_text: &str, json_mode: bool) -> Result<String> {
    let url = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));
    let mut body = json!({
        "model": cfg.model,
        "temperature": 0,
        "messages": [
            {"role": "system", "content": prompt::system_prompt()},
            {"role": "user", "content": user_text}
        ]
    });
    if json_mode {
        body["response_format"] = json!({"type": "json_object"});
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .into();

    let mut request = agent.post(&url).header("Content-Type", "application/json");
    if !cfg.api_key.trim().is_empty() {
        request = request.header("Authorization", format!("Bearer {}", cfg.api_key.trim()));
    }

    let mut response = match request.send_json(&body) {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(code)) if json_mode && (code == 400 || code == 422) => {
            // Some OpenAI-compatible servers reject `response_format`; retry without it.
            return chat(cfg, user_text, false);
        }
        Err(e) => return Err(EvoError::Other(format!("LLM request to {url} failed: {e}"))),
    };

    let value: Value = response
        .body_mut()
        .read_json()
        .map_err(|e| EvoError::Other(format!("LLM response is not valid JSON: {e}")))?;
    extract_content(&value)
        .ok_or_else(|| EvoError::Other("LLM response has no choices[0].message.content".into()))
}

fn extract_content(value: &Value) -> Option<String> {
    let content = value
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?;
    match content {
        Value::String(s) => {
            if s.trim().is_empty() {
                None
            } else {
                Some(s.clone())
            }
        }
        Value::Array(parts) => {
            let mut out = String::new();
            for part in parts {
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    out.push_str(text);
                }
            }
            if out.trim().is_empty() {
                None
            } else {
                Some(out)
            }
        }
        _ => None,
    }
}

/// Parse a `Plan` out of model output, tolerating markdown code fences and
/// leading/trailing prose around the JSON object.
pub fn plan_from_text(text: &str) -> Result<Plan> {
    let cleaned = strip_code_fence(text);
    if let Ok(plan) = serde_json::from_str::<Plan>(&cleaned) {
        return Ok(plan);
    }
    if let Some(plan) = find_plan_object(&cleaned) {
        return Ok(plan);
    }
    let preview: String = text.chars().take(200).collect();
    Err(EvoError::Validation(format!(
        "could not parse a plan from model output: {preview}"
    )))
}

/// Scan for complete top-level `{...}` objects while ignoring braces inside
/// JSON strings, and return the first one that deserializes as a [`Plan`].
/// This tolerates prose such as "use `{}` as placeholder" or trailing braces
/// after the plan, which the old first-`{`..last-`}` slice rejected.
fn find_plan_object(text: &str) -> Option<Plan> {
    let bytes = text.as_bytes();
    // Track every unmatched `{`, not just a single top-level one. Prose before
    // the JSON can contain an unbalanced `{` (e.g. "note: {oops"), which used
    // to keep the depth above zero and hide a perfectly valid plan after it.
    // On each `}` try the innermost candidate first; the full plan is matched
    // when its outermost brace closes.
    let mut starts: Vec<usize> = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => starts.push(i),
            b'}' => {
                if let Some(s) = starts.pop() {
                    if let Ok(plan) = serde_json::from_str::<Plan>(&text[s..=i]) {
                        return Some(plan);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_code_fence(s: &str) -> String {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix("```") {
        let rest = rest.split_once('\n').map(|(_, r)| r).unwrap_or(rest);
        let rest = rest.trim_end();
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim().to_string();
        }
        return rest.trim().to_string();
    }
    t.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_env_trims_whitespace_around_llm_settings() {
        std::env::set_var("EVOERP_LLM_BASE_URL", "  https://llm.example/v1  ");
        std::env::set_var("EVOERP_LLM_MODEL", "  test-model\t");
        std::env::set_var("EVOERP_LLM_API_KEY", "  sk-test  ");
        let cfg = LlmConfig::from_env().expect("config should be present");
        assert_eq!(cfg.base_url, "https://llm.example/v1");
        assert_eq!(cfg.model, "test-model");
        assert_eq!(cfg.api_key, "sk-test");
        std::env::remove_var("EVOERP_LLM_BASE_URL");
        std::env::remove_var("EVOERP_LLM_MODEL");
        std::env::remove_var("EVOERP_LLM_API_KEY");
    }

    #[test]
    fn parses_fenced_plan() {
        let text = "```json\n{\"title\":\"t\",\"actions\":[{\"op\":\"create_customer\",\"args\":{\"name\":\"A\"}}]}\n```";
        let plan = plan_from_text(text).unwrap();
        assert_eq!(plan.actions[0].op, "create_customer");
    }

    #[test]
    fn parses_plan_with_surrounding_prose() {
        let text = "Here is the plan:\n{\"actions\":[{\"op\":\"stock_in\",\"args\":{\"sku\":\"A\",\"qty\":1}}]}\nDone.";
        let plan = plan_from_text(text).unwrap();
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(plan.actions[0].op, "stock_in");
    }

    #[test]
    fn parses_plan_after_prose_braces_and_trailing_text() {
        let text = "Use `{}` for placeholders. Note: {not json}.\nPlan:\n{\"title\":\"t\",\"actions\":[{\"op\":\"create_customer\",\"args\":{\"name\":\"A {B}\"}}]} trailing } brace";
        let plan = plan_from_text(text).unwrap();
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(plan.actions[0].args["name"], "A {B}");
    }

    #[test]
    fn parses_plan_after_unbalanced_prose_brace() {
        let text = "Note: {oops, this prose brace is never closed.\nPlan:\n{\"title\":\"t\",\"actions\":[{\"op\":\"create_customer\",\"args\":{\"name\":\"A {B}\"}}]}";
        let plan = plan_from_text(text).expect("valid plan after unbalanced prose brace");
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(plan.actions[0].args["name"], "A {B}");
    }

    #[test]
    fn rejects_garbage() {
        assert!(plan_from_text("sorry, I cannot do that").is_err());
    }

    #[test]
    fn extracts_string_and_array_content() {
        let v = json!({"choices": [{"message": {"content": "hi"}}]});
        assert_eq!(extract_content(&v).as_deref(), Some("hi"));

        let v = json!({"choices": [{"message": {"content": [
            {"type": "text", "text": "a"},
            {"type": "text", "text": "b"}
        ]}}]});
        assert_eq!(extract_content(&v).as_deref(), Some("ab"));
    }
}
