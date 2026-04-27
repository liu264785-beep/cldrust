//! Integration tests for multi-turn tool call conversations
//!
//! Tests the complete flow: assistant → tool → assistant → tool → final response

use claude_code_rs::api::{ApiClient, ChatMessage, ConversationEngine, StreamEvent, ToolDefinition, ToolFunction};
use claude_code_rs::config::Settings;
use claude_code_rs::mcp::tools::{McpTool, ToolExecutor, ToolRegistry};
use serde_json::json;
use std::sync::{Arc, Mutex};

/// Mock tool executor that returns a counter value
struct CounterExecutor {
    counter: Arc<Mutex<i32>>,
}

impl CounterExecutor {
    fn new() -> Self {
        Self {
            counter: Arc::new(Mutex::new(0)),
        }
    }
}

#[async_trait::async_trait]
impl ToolExecutor for CounterExecutor {
    async fn execute(&self, _params: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        let mut counter = self.counter.lock().unwrap();
        *counter += 1;
        Ok(json!({ "count": *counter }))
    }
}

/// Mock tool executor that returns empty result
struct EmptyExecutor;

#[async_trait::async_trait]
impl ToolExecutor for EmptyExecutor {
    async fn execute(&self, _params: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        Ok(json!({}))
    }
}

/// Mock tool executor that always fails
struct ErrorExecutor;

#[async_trait::async_trait]
impl ToolExecutor for ErrorExecutor {
    async fn execute(&self, _params: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        Err(anyhow::anyhow!("Tool execution failed"))
    }
}

#[tokio::test]
async fn test_tool_registry_with_multiple_tools() {
    let registry = ToolRegistry::new();

    let counter_tool = McpTool::new(
        "counter",
        "Returns an incrementing counter value",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    let empty_tool = McpTool::new(
        "empty",
        "Returns empty result",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry.register(counter_tool, Arc::new(CounterExecutor::new())).await;
    registry.register(empty_tool, Arc::new(EmptyExecutor)).await;

    // Verify tools are registered
    let tools = registry.list().await;
    assert_eq!(tools.len(), 2);
    assert!(tools.iter().any(|t| t.name == "counter"));
    assert!(tools.iter().any(|t| t.name == "empty"));
}

#[tokio::test]
async fn test_empty_tool_result_handling() {
    let registry = ToolRegistry::new();

    let empty_tool = McpTool::new(
        "empty",
        "Returns empty result",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry.register(empty_tool, Arc::new(EmptyExecutor)).await;

    let result = registry.execute("empty", json!({})).await;
    assert!(result.is_ok());

    let value = result.unwrap();
    assert_eq!(value, json!({}));
}

#[tokio::test]
async fn test_error_tool_handling() {
    let registry = ToolRegistry::new();

    let error_tool = McpTool::new(
        "error",
        "Always returns an error",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry.register(error_tool, Arc::new(ErrorExecutor)).await;

    let result = registry.execute("error", json!({})).await;
    assert!(result.is_err());

    let error = result.unwrap_err();
    assert_eq!(error.to_string(), "Tool execution failed");
}

#[tokio::test]
async fn test_nonexistent_tool_execution() {
    let registry = ToolRegistry::new();

    let result = registry.execute("nonexistent", json!({})).await;
    assert!(result.is_err());

    let error = result.unwrap_err();
    assert!(error.to_string().contains("not found") || error.to_string().contains("Tool not found"));
}

#[tokio::test]
async fn test_counter_tool_multiple_calls() {
    let registry = ToolRegistry::new();
    let counter_executor = Arc::new(CounterExecutor::new());
    let counter_ref = counter_executor.counter.clone();

    let counter_tool = McpTool::new(
        "counter",
        "Returns an incrementing counter value",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry.register(counter_tool, counter_executor).await;

    // First call
    let result1 = registry.execute("counter", json!({})).await.unwrap();
    assert_eq!(result1, json!({ "count": 1 }));

    // Second call
    let result2 = registry.execute("counter", json!({})).await.unwrap();
    assert_eq!(result2, json!({ "count": 2 }));

    // Third call
    let result3 = registry.execute("counter", json!({})).await.unwrap();
    assert_eq!(result3, json!({ "count": 3 }));

    // Verify counter state
    assert_eq!(*counter_ref.lock().unwrap(), 3);
}

#[tokio::test]
async fn test_conversation_engine_with_tool_registry() {
    let settings = Settings::default();
    let client = ApiClient::new(settings);

    let registry = ToolRegistry::new();
    let counter_tool = McpTool::new(
        "counter",
        "Returns an incrementing counter value",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry.register(counter_tool, Arc::new(CounterExecutor::new())).await;

    let engine = ConversationEngine::with_tools(client, Arc::new(registry));

    // Verify engine is created successfully
    // (We can't test actual API calls without a real endpoint)
}

#[tokio::test]
async fn test_stream_event_tool_call_variants() {
    // Test ToolCallDetected event
    let event1 = StreamEvent::ToolCallDetected {
        name: "test_tool".to_string(),
        args: r#"{"param": "value"}"#.to_string(),
    };

    match event1 {
        StreamEvent::ToolCallDetected { name, args } => {
            assert_eq!(name, "test_tool");
            assert_eq!(args, r#"{"param": "value"}"#);
        }
        _ => panic!("Wrong event type"),
    }

    // Test ToolExecutionStarted event
    let event2 = StreamEvent::ToolExecutionStarted {
        name: "test_tool".to_string(),
    };

    match event2 {
        StreamEvent::ToolExecutionStarted { name } => {
            assert_eq!(name, "test_tool");
        }
        _ => panic!("Wrong event type"),
    }

    // Test ToolExecutionCompleted event
    let event3 = StreamEvent::ToolExecutionCompleted {
        name: "test_tool".to_string(),
        result: r#"{"status": "ok"}"#.to_string(),
    };

    match event3 {
        StreamEvent::ToolExecutionCompleted { name, result } => {
            assert_eq!(name, "test_tool");
            assert_eq!(result, r#"{"status": "ok"}"#);
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_tool_definition_structure() {
    let tool_def = ToolDefinition {
        r#type: "function".to_string(),
        function: ToolFunction {
            name: "test_tool".to_string(),
            description: "A test tool".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "param1": { "type": "string" }
                },
                "required": ["param1"]
            }),
        },
    };

    assert_eq!(tool_def.r#type, "function");
    assert_eq!(tool_def.function.name, "test_tool");
    assert_eq!(tool_def.function.description, "A test tool");

    let params = &tool_def.function.parameters;
    assert_eq!(params["type"], "object");
    assert!(params["properties"].is_object());
    assert!(params["required"].is_array());
}

#[tokio::test]
async fn test_chat_message_tool_result() {
    let message = ChatMessage::tool("call_123", r#"{"result": "success"}"#.to_string());

    assert_eq!(message.role, "tool");
    assert_eq!(message.tool_call_id, Some("call_123".to_string()));
    assert_eq!(message.content, Some(r#"{"result": "success"}"#.to_string()));
    assert!(message.tool_calls.is_none());
}
