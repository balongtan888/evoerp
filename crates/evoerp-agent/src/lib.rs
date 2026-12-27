//! EvoERP agent layer ("AI 业务编排层"): turns a natural-language request into
//! a validated [`evoerp_core::plan::Plan`] using any OpenAI-compatible chat
//! completion endpoint.

pub mod llm;
pub mod prompt;
