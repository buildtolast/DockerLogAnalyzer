use crate::error::DlaError;
use serde::{Deserialize, Serialize};

const CLAUDE_API_URL: &str = "https://api.anthropic.com/v1/messages";
const CLAUDE_MODEL: &str = "claude-sonnet-4-20250514";

#[derive(Serialize)]
struct ClaudeRequest {
    model: String,
    max_tokens: u32,
    messages: Vec<Message>,
}

#[derive(Serialize)]
struct Message {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct ClaudeResponse {
    content: Vec<ContentBlock>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: String,
    text: Option<String>,
}

/// Call Claude API to generate a log summary
pub async fn call_claude(api_key: &str, prompt: &str) -> Result<String, DlaError> {
    let client = reqwest::Client::new();

    let request = ClaudeRequest {
        model: CLAUDE_MODEL.to_string(),
        max_tokens: 1024,
        messages: vec![Message {
            role: "user".to_string(),
            content: prompt.to_string(),
        }],
    };

    let response = client
        .post(CLAUDE_API_URL)
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&request)
        .send()
        .await
        .map_err(|e| DlaError::Anthropic(format!("Request failed: {}", e)))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(DlaError::Anthropic(format!("API error ({}): {}", status, body)));
    }

    let claude_response: ClaudeResponse = response
        .json()
        .await
        .map_err(|e| DlaError::Anthropic(format!("Response parse error: {}", e)))?;

    let text = claude_response.content
        .iter()
        .filter(|c| c.content_type == "text")
        .filter_map(|c| c.text.as_deref())
        .collect::<Vec<&str>>()
        .join("\n");

    if text.is_empty() {
        return Err(DlaError::Anthropic("Empty response from Claude".into()));
    }

    Ok(text)
}
