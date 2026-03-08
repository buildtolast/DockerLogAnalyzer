use crate::error::DlaError;
use serde::{Deserialize, Serialize};

const CLAUDE_API_URL: &str = "https://api.anthropic.com/v1/messages";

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Deserialize)]
struct ClaudeResponse {
    content: Vec<ContentBlock>,
    #[serde(default)]
    usage: Option<ClaudeUsage>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: String,
    text: Option<String>,
}

/// Result from a Claude API call, including usage metrics
#[derive(Debug, Clone)]
pub struct ClaudeResult {
    pub text: String,
    pub usage: Option<ClaudeUsage>,
    pub model: Option<String>,
}

/// Call Claude API to generate a log summary
pub async fn call_claude(api_key: &str, model: &str, prompt: &str) -> Result<ClaudeResult, DlaError> {
    let client = reqwest::Client::new();

    let request = ClaudeRequest {
        model: model.to_string(),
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

    Ok(ClaudeResult {
        text,
        usage: claude_response.usage,
        model: claude_response.model,
    })
}
