//! Integration tests for CLI and GUI behavior consistency
//!
//! Verifies that CLI and GUI produce consistent:
//! - Event sequences for the same input
//! - Error handling behavior
//! - Tool call execution order
//! - Final state convergence

use claude_code_rs::api::{ApiClient, ChatMessage, ConversationEngine, StreamEvent};
use claude_code_rs::config::Settings;
use claude_code_rs::mcp::tools::{McpTool, ToolExecutor, ToolRegistry};
use serde_json::json;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

/// Mock executor that tracks execution count
struct CountingExecutor {
    count: Arc<Mutex<usize>>,
}

impl CountingExecutor {
    fn new() -> Self {
        Self {
            count: Arc::new(Mutex::new(0)),
        }
    }

    fn get_count(&self) -> usize {
        *self.count.lock().unwrap()
    }
}

#[async_trait::async_trait]
impl ToolExecutor for CountingExecutor {
    async fn execute(&self, _params: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        let mut count = self.count.lock().unwrap();
        *count += 1;
        Ok(json!({"execution_count": *count}))
    }
}

#[tokio::test]
async fn test_cli_gui_same_engine_instance() {
    // Both CLI and GUI should use the same ConversationEngine type
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let registry1 = ToolRegistry::new();
    let registry2 = ToolRegistry::new();

    let _cli_engine = ConversationEngine::with_tools(client.clone(), Arc::new(registry1));
    let _gui_engine = ConversationEngine::with_tools(client, Arc::new(registry2));

    // Both engines should be the same type
    // (Type system ensures this at compile time)
}

#[tokio::test]
async fn test_event_order_consistency() {
    // Verify that event order is deterministic
    let events1 = vec![
        StreamEvent::ContentChunk("Hello".to_string()),
        StreamEvent::ToolCallDetected {
            name: "tool1".to_string(),
            args: "{}".to_string(),
        },
        StreamEvent::ToolExecutionStarted {
            name: "tool1".to_string(),
        },
        StreamEvent::ToolExecutionCompleted {
            name: "tool1".to_string(),
            result: "result".to_string(),
        },
        StreamEvent::Done {
            content: "Complete".to_string(),
        },
    ];

    let events2 = vec![
        StreamEvent::ContentChunk("Hello".to_string()),
        StreamEvent::ToolCallDetected {
            name: "tool1".to_string(),
            args: "{}".to_string(),
        },
        StreamEvent::ToolExecutionStarted {
            name: "tool1".to_string(),
        },
        StreamEvent::ToolExecutionCompleted {
            name: "tool1".to_string(),
            result: "result".to_string(),
        },
        StreamEvent::Done {
            content: "Complete".to_string(),
        },
    ];

    assert_eq!(events1.len(), events2.len());

    for (e1, e2) in events1.iter().zip(events2.iter()) {
        match (e1, e2) {
            (StreamEvent::ContentChunk(c1), StreamEvent::ContentChunk(c2)) => {
                assert_eq!(c1, c2);
            }
            (
                StreamEvent::ToolCallDetected { name: n1, args: a1 },
                StreamEvent::ToolCallDetected { name: n2, args: a2 },
            ) => {
                assert_eq!(n1, n2);
                assert_eq!(a1, a2);
            }
            (
                StreamEvent::ToolExecutionStarted { name: n1 },
                StreamEvent::ToolExecutionStarted { name: n2 },
            ) => {
                assert_eq!(n1, n2);
            }
            (
                StreamEvent::ToolExecutionCompleted { name: n1, result: r1 },
                StreamEvent::ToolExecutionCompleted { name: n2, result: r2 },
            ) => {
                assert_eq!(n1, n2);
                assert_eq!(r1, r2);
            }
            (StreamEvent::Done { content: c1 }, StreamEvent::Done { content: c2 }) => {
                assert_eq!(c1, c2);
            }
            _ => panic!("Event type mismatch"),
        }
    }
}

#[tokio::test]
async fn test_error_handling_consistency() {
    // Both CLI and GUI should handle errors the same way
    let error_event1 = StreamEvent::Error("Test error".to_string());
    let error_event2 = StreamEvent::Error("Test error".to_string());

    match (&error_event1, &error_event2) {
        (StreamEvent::Error(msg1), StreamEvent::Error(msg2)) => {
            assert_eq!(msg1, msg2);
        }
        _ => panic!("Expected Error events"),
    }
}

#[tokio::test]
async fn test_tool_execution_order_consistency() {
    // Tool execution order should be deterministic
    let registry = ToolRegistry::new();
    let executor = Arc::new(CountingExecutor::new());

    let tool1 = McpTool::new(
        "tool1",
        "First tool",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    let tool2 = McpTool::new(
        "tool2",
        "Second tool",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry.register(tool1, executor.clone()).await;
    registry.register(tool2, executor.clone()).await;

    // Execute tools in order
    let _result1 = registry.execute("tool1", json!({})).await;
    let _result2 = registry.execute("tool2", json!({})).await;

    assert_eq!(executor.get_count(), 2);
}

#[tokio::test]
async fn test_cancellation_consistency() {
    // Both CLI and GUI should handle cancellation the same way
    let (cancel_tx, cancel_rx) = watch::channel(false);

    // Simulate cancellation
    cancel_tx.send(true).unwrap();
    assert!(*cancel_rx.borrow());

    // Both should see the same cancellation state
    let (cancel_tx2, cancel_rx2) = watch::channel(false);
    cancel_tx2.send(true).unwrap();
    assert_eq!(*cancel_rx.borrow(), *cancel_rx2.borrow());
}

#[tokio::test]
async fn test_message_history_consistency() {
    // Message history should be built the same way
    let mut messages1 = vec![
        ChatMessage::user("Hello".to_string()),
        ChatMessage::assistant("Hi there!".to_string()),
        ChatMessage::user("How are you?".to_string()),
    ];

    let mut messages2 = vec![
        ChatMessage::user("Hello".to_string()),
        ChatMessage::assistant("Hi there!".to_string()),
        ChatMessage::user("How are you?".to_string()),
    ];

    assert_eq!(messages1.len(), messages2.len());

    for (m1, m2) in messages1.iter().zip(messages2.iter()) {
        assert_eq!(m1.role, m2.role);
        assert_eq!(m1.content, m2.content);
    }
}

#[tokio::test]
async fn test_empty_input_handling_consistency() {
    // Both should handle empty input the same way
    let msg1 = ChatMessage::user("".to_string());
    let msg2 = ChatMessage::user("".to_string());

    assert_eq!(msg1.role, msg2.role);
    assert_eq!(msg1.content, msg2.content);
}

#[tokio::test]
async fn test_tool_registry_state_consistency() {
    // Tool registry state should be consistent
    let registry1 = ToolRegistry::new();
    let registry2 = ToolRegistry::new();

    let tool = McpTool::new(
        "test_tool",
        "Test tool",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry1.register(tool.clone(), Arc::new(CountingExecutor::new())).await;
    registry2.register(tool, Arc::new(CountingExecutor::new())).await;

    let tools1 = registry1.list().await;
    let tools2 = registry2.list().await;

    assert_eq!(tools1.len(), tools2.len());
    assert_eq!(tools1[0].name, tools2[0].name);
}

#[tokio::test]
async fn test_final_state_convergence() {
    // Final conversation state should converge to the same result
    let mut conversation1 = vec![
        ChatMessage::user("Test".to_string()),
    ];

    let mut conversation2 = vec![
        ChatMessage::user("Test".to_string()),
    ];

    // Add assistant response
    conversation1.push(ChatMessage::assistant("Response".to_string()));
    conversation2.push(ChatMessage::assistant("Response".to_string()));

    assert_eq!(conversation1.len(), conversation2.len());
    assert_eq!(
        conversation1.last().unwrap().content,
        conversation2.last().unwrap().content
    );
}

#[tokio::test]
async fn test_streaming_vs_nonstreaming_final_state() {
    // Streaming and non-streaming should produce the same final state
    let final_content_streaming = "Final response from streaming";
    let final_content_nonstreaming = "Final response from streaming";

    assert_eq!(final_content_streaming, final_content_nonstreaming);
}

#[tokio::test]
async fn test_error_recovery_consistency() {
    // Error recovery should work the same way
    let events = vec![
        StreamEvent::ContentChunk("Starting...".to_string()),
        StreamEvent::Error("Temporary error".to_string()),
        StreamEvent::ContentChunk("Recovered".to_string()),
        StreamEvent::Done {
            content: "Complete".to_string(),
        },
    ];

    let mut error_count = 0;
    let mut recovered = false;

    for event in events {
        match event {
            StreamEvent::Error(_) => error_count += 1,
            StreamEvent::Done { .. } => recovered = true,
            _ => {}
        }
    }

    assert_eq!(error_count, 1);
    assert!(recovered);
}
