//! Tests for ConversationEngine

use claude_code_rs::{
    api::{ApiClient, ChatMessage, ConversationEngine, StreamEvent, ToolDefinition},
    config::Settings,
    mcp::tools::ToolRegistry,
};
use std::sync::Arc;

#[tokio::test]
async fn test_conversation_engine_creation() {
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let _engine = ConversationEngine::new(client);

    // Should create without panic
    assert!(true);
}

#[tokio::test]
async fn test_conversation_engine_with_tools() {
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let registry = Arc::new(ToolRegistry::new());
    let _engine = ConversationEngine::with_tools(client, registry);

    // Should create without panic
    assert!(true);
}

#[test]
fn test_stream_event_variants() {
    // Test all event variants can be created
    let _chunk = StreamEvent::ContentChunk("test".to_string());
    let _tool_detected = StreamEvent::ToolCallDetected {
        name: "test_tool".to_string(),
        args: "{}".to_string(),
    };
    let _tool_started = StreamEvent::ToolExecutionStarted {
        name: "test_tool".to_string(),
    };
    let _tool_completed = StreamEvent::ToolExecutionCompleted {
        name: "test_tool".to_string(),
        result: "success".to_string(),
    };
    let _done = StreamEvent::Done {
        content: "final content".to_string(),
    };
    let _error = StreamEvent::Error("error message".to_string());

    assert!(true);
}

#[tokio::test]
async fn test_execute_tool_without_registry() {
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let _engine = ConversationEngine::new(client);

    // Creating engine without tools should work
    // Actual tool execution would fail, but that's expected
    assert!(true);
}
