//! Conversation Engine - Unified streaming + tool call handler
//!
//! Provides a single reusable pipeline for:
//! - Streaming API requests
//! - SSE chunk parsing
//! - Tool call detection and execution
//! - Multi-turn conversations with tool results

use super::{ApiClient, ChatMessage, ToolDefinition, ToolCall};
use crate::mcp::tools::ToolRegistry;
use std::sync::Arc;
use tokio::sync::watch;

/// Events emitted during conversation processing
#[derive(Debug, Clone)]
pub enum StreamEvent {
    /// Content chunk received (for typewriter effect)
    ContentChunk(String),
    /// Tool call detected (name, args)
    ToolCallDetected { name: String, args: String },
    /// Tool execution started
    ToolExecutionStarted { name: String },
    /// Tool execution completed
    ToolExecutionCompleted { name: String, result: String },
    /// Conversation completed with final content
    Done { content: String },
    /// Error occurred
    Error(String),
}

/// Unified conversation engine
pub struct ConversationEngine {
    client: ApiClient,
    tool_registry: Option<Arc<ToolRegistry>>,
    cancellation_token: Option<watch::Receiver<bool>>,
}

impl ConversationEngine {
    /// Create a new conversation engine
    pub fn new(client: ApiClient) -> Self {
        Self {
            client,
            tool_registry: None,
            cancellation_token: None,
        }
    }

    /// Create with tool registry for tool call support
    pub fn with_tools(client: ApiClient, tool_registry: Arc<ToolRegistry>) -> Self {
        Self {
            client,
            tool_registry: Some(tool_registry),
            cancellation_token: None,
        }
    }

    /// Add cancellation support
    pub fn with_cancellation(mut self, cancel_rx: watch::Receiver<bool>) -> Self {
        self.cancellation_token = Some(cancel_rx);
        self
    }

    /// Check if operation should be cancelled
    fn is_cancelled(&self) -> bool {
        if let Some(ref rx) = self.cancellation_token {
            *rx.borrow()
        } else {
            false
        }
    }

    /// Execute a complete conversation with automatic tool call handling
    pub async fn execute_conversation(
        &self,
        mut messages: Vec<ChatMessage>,
        tools: Vec<ToolDefinition>,
        max_iterations: usize,
    ) -> Result<(String, Vec<ChatMessage>), String> {
        let mut iteration = 0;

        loop {
            // Check for cancellation
            if self.is_cancelled() {
                return Err("Operation cancelled".to_string());
            }

            if iteration >= max_iterations {
                return Err("Max iterations reached".to_string());
            }
            iteration += 1;

            // Make API request
            let response = self.client.chat(messages.clone(), Some(tools.clone()))
                .await
                .map_err(|e| e.to_string())?;

            if let Some(choice) = response.choices.first() {
                let message = &choice.message;

                // Check for tool calls
                if let Some(tool_calls) = &message.tool_calls {
                    if !tool_calls.is_empty() {
                        // Add assistant message with tool calls
                        messages.push(ChatMessage {
                            role: "assistant".to_string(),
                            content: message.content.clone(),
                            tool_calls: Some(tool_calls.clone()),
                            tool_call_id: None,
                        });

                        // Execute tools
                        for tool_call in tool_calls {
                            // Check cancellation before each tool execution
                            if self.is_cancelled() {
                                return Err("Operation cancelled".to_string());
                            }
                            let result = self.execute_tool(tool_call).await?;
                            messages.push(ChatMessage::tool(&tool_call.id, result));
                        }

                        // Continue loop for next iteration
                        continue;
                    }
                }

                // No tool calls, return final content
                if let Some(content) = &message.content {
                    messages.push(ChatMessage::assistant(content.clone()));
                    return Ok((content.clone(), messages));
                }
            }

            return Err("No response from API".to_string());
        }
    }

    /// Execute streaming conversation with event callbacks
    pub async fn execute_streaming<F>(
        &self,
        mut messages: Vec<ChatMessage>,
        tools: Vec<ToolDefinition>,
        mut on_event: F,
    ) -> Result<(String, Vec<ChatMessage>), String>
    where
        F: FnMut(StreamEvent) + Send,
    {
        // Check for cancellation before starting
        if self.is_cancelled() {
            on_event(StreamEvent::Error("Operation cancelled".to_string()));
            return Err("Operation cancelled".to_string());
        }

        // Try streaming first
        match self.try_streaming(&messages, &tools, &mut on_event).await {
            Ok(content) => {
                messages.push(ChatMessage::assistant(content.clone()));
                on_event(StreamEvent::Done { content: content.clone() });
                return Ok((content, messages));
            }
            Err(e) if e.contains("tool_calls") => {
                // Tool calls detected, fall back to non-streaming
                return self.execute_conversation_with_events(messages, tools, on_event).await;
            }
            Err(e) if e.contains("cancelled") => {
                on_event(StreamEvent::Error(e.clone()));
                return Err(e);
            }
            Err(e) => return Err(e),
        }
    }

    /// Try streaming without tool calls
    async fn try_streaming<F>(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
        on_event: &mut F,
    ) -> Result<String, String>
    where
        F: FnMut(StreamEvent),
    {
        // Check cancellation before API call
        if self.is_cancelled() {
            return Err("Operation cancelled".to_string());
        }

        let response = self.client.chat_stream(messages.to_vec(), Some(tools.to_vec()))
            .await
            .map_err(|e| e.to_string())?;

        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes);

        // Check for tool calls by parsing JSON structure
        let has_tool_calls = text.lines()
            .filter(|line| line.starts_with("data: "))
            .any(|line| {
                let data = &line[6..];
                if data == "[DONE]" {
                    return false;
                }
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(choices) = json.get("choices").and_then(|c| c.as_array()) {
                        if let Some(choice) = choices.first() {
                            if let Some(delta) = choice.get("delta") {
                                return delta.get("tool_calls").is_some();
                            }
                        }
                    }
                }
                false
            });

        if has_tool_calls {
            return Err("tool_calls detected".to_string());
        }

        // Parse SSE stream
        let mut full_content = String::new();
        for line in text.lines() {
            // Check cancellation during streaming
            if self.is_cancelled() {
                return Err("Operation cancelled".to_string());
            }

            if line.starts_with("data: ") {
                let data = &line[6..];
                if data == "[DONE]" {
                    break;
                }

                if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(choices) = json.get("choices").and_then(|c| c.as_array()) {
                        if let Some(choice) = choices.first() {
                            if let Some(delta) = choice.get("delta") {
                                if let Some(content) = delta.get("content").and_then(|c| c.as_str()) {
                                    full_content.push_str(content);
                                    on_event(StreamEvent::ContentChunk(full_content.clone()));
                                }
                            }
                        }
                    }
                }
            }
        }

        if full_content.is_empty() {
            Err("No content received".to_string())
        } else {
            Ok(full_content)
        }
    }

    /// Execute conversation with tool calls and events
    async fn execute_conversation_with_events<F>(
        &self,
        mut messages: Vec<ChatMessage>,
        tools: Vec<ToolDefinition>,
        mut on_event: F,
    ) -> Result<(String, Vec<ChatMessage>), String>
    where
        F: FnMut(StreamEvent),
    {
        let max_iterations = 10;
        let mut iteration = 0;

        loop {
            // Check for cancellation
            if self.is_cancelled() {
                on_event(StreamEvent::Error("Operation cancelled".to_string()));
                return Err("Operation cancelled".to_string());
            }

            if iteration >= max_iterations {
                on_event(StreamEvent::Error("Max iterations reached".to_string()));
                return Err("Max iterations reached".to_string());
            }
            iteration += 1;

            let response = self.client.chat(messages.clone(), Some(tools.clone()))
                .await
                .map_err(|e| {
                    on_event(StreamEvent::Error(e.to_string()));
                    e.to_string()
                })?;

            if let Some(choice) = response.choices.first() {
                let message = &choice.message;

                // Check for tool calls
                if let Some(tool_calls) = &message.tool_calls {
                    if !tool_calls.is_empty() {
                        // Add assistant message
                        messages.push(ChatMessage {
                            role: "assistant".to_string(),
                            content: message.content.clone(),
                            tool_calls: Some(tool_calls.clone()),
                            tool_call_id: None,
                        });

                        // Execute tools
                        for tool_call in tool_calls {
                            // Check cancellation before each tool
                            if self.is_cancelled() {
                                on_event(StreamEvent::Error("Operation cancelled".to_string()));
                                return Err("Operation cancelled".to_string());
                            }

                            on_event(StreamEvent::ToolCallDetected {
                                name: tool_call.function.name.clone(),
                                args: tool_call.function.arguments.clone(),
                            });

                            on_event(StreamEvent::ToolExecutionStarted {
                                name: tool_call.function.name.clone(),
                            });

                            let result = self.execute_tool(tool_call).await?;

                            on_event(StreamEvent::ToolExecutionCompleted {
                                name: tool_call.function.name.clone(),
                                result: result.clone(),
                            });

                            messages.push(ChatMessage::tool(&tool_call.id, result));
                        }

                        continue;
                    }
                }

                // No tool calls, return final content
                if let Some(content) = &message.content {
                    messages.push(ChatMessage::assistant(content.clone()));
                    on_event(StreamEvent::Done { content: content.clone() });
                    return Ok((content.clone(), messages));
                }
            }

            on_event(StreamEvent::Error("No response from API".to_string()));
            return Err("No response from API".to_string());
        }
    }

    /// Execute a single tool call
    async fn execute_tool(&self, tool_call: &ToolCall) -> Result<String, String> {
        let registry = self.tool_registry.as_ref()
            .ok_or_else(|| "Tool registry not configured".to_string())?;

        let params: serde_json::Value = serde_json::from_str(&tool_call.function.arguments)
            .map_err(|e| format!("Failed to parse tool arguments: {}", e))?;

        let result = registry.execute(&tool_call.function.name, params)
            .await
            .map_err(|e| e.to_string())?;

        serde_json::to_string(&result).map_err(|e| e.to_string())
    }
}
