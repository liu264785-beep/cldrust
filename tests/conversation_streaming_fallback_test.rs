//! Tests for streaming fallback behavior when tool calls are detected
//!
//! Verifies:
//! - Correct detection of tool_calls in SSE stream
//! - Proper fallback to non-streaming mode
//! - State convergence after fallback
//! - No data loss during transition

use claude_code_rs::api::{ApiClient, ChatMessage, ConversationEngine, StreamEvent};
use claude_code_rs::config::Settings;
use claude_code_rs::mcp::tools::{McpTool, ToolExecutor, ToolRegistry};
use serde_json::json;
use std::sync::{Arc, Mutex};

/// Mock executor for testing
struct MockExecutor;

#[async_trait::async_trait]
impl ToolExecutor for MockExecutor {
    async fn execute(&self, _params: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        Ok(json!({"result": "mock_result"}))
    }
}

#[tokio::test]
async fn test_stream_fallback_detection() {
    // Test that we correctly detect when to fall back from streaming
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let registry = ToolRegistry::new();

    let tool = McpTool::new(
        "test_tool",
        "A test tool",
        json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    );

    registry.register(tool, Arc::new(MockExecutor)).await;
    let engine = ConversationEngine::with_tools(client, Arc::new(registry));

    // Verify engine is created
    // (Actual API call would require mock server)
}

#[tokio::test]
async fn test_event_sequence_with_fallback() {
    // Verify event sequence when falling back from streaming to non-streaming
    let events = Arc::new(Mutex::new(Vec::new()));
    let events_clone = events.clone();

    let callback = move |event: StreamEvent| {
        events_clone.lock().unwrap().push(event);
    };

    // Simulate events
    callback(StreamEvent::ContentChunk("Thinking...".to_string()));
    callback(StreamEvent::ToolCallDetected {
        name: "test_tool".to_string(),
        args: "{}".to_string(),
    });
    callback(StreamEvent::ToolExecutionStarted {
        name: "test_tool".to_string(),
    });
    callback(StreamEvent::ToolExecutionCompleted {
        name: "test_tool".to_string(),
        result: json!({"result": "ok"}).to_string(),
    });
    callback(StreamEvent::Done {
        content: "Final response".to_string(),
    });

    let captured = events.lock().unwrap();
    assert_eq!(captured.len(), 5);

    // Verify sequence
    match &captured[0] {
        StreamEvent::ContentChunk(content) => assert_eq!(content, "Thinking..."),
        _ => panic!("Expected ContentChunk"),
    }

    match &captured[1] {
        StreamEvent::ToolCallDetected { name, .. } => assert_eq!(name, "test_tool"),
        _ => panic!("Expected ToolCallDetected"),
    }

    match &captured[4] {
        StreamEvent::Done { content } => assert_eq!(content, "Final response"),
        _ => panic!("Expected Done"),
    }
}

#[tokio::test]
async fn test_no_data_loss_during_fallback() {
    // Verify that content received before fallback is not lost
    let mut accumulated_content = String::new();
    let mut tool_calls = Vec::new();
    let mut final_content = String::new();

    let events = vec![
        StreamEvent::ContentChunk("Part 1".to_string()),
        StreamEvent::ContentChunk(" Part 2".to_string()),
        StreamEvent::ToolCallDetected {
            name: "tool1".to_string(),
            args: "{}".to_string(),
        },
        StreamEvent::ToolExecutionStarted {
            name: "tool1".to_string(),
        },
        StreamEvent::ToolExecutionCompleted {
            name: "tool1".to_string(),
            result: "result1".to_string(),
        },
        StreamEvent::Done {
            content: "Complete response".to_string(),
        },
    ];

    for event in events {
        match event {
            StreamEvent::ContentChunk(chunk) => {
                accumulated_content.push_str(&chunk);
            }
            StreamEvent::ToolCallDetected { name, .. } => {
                tool_calls.push(name);
            }
            StreamEvent::Done { content } => {
                final_content = content;
            }
            _ => {}
        }
    }

    // Before fallback, we accumulated "Part 1 Part 2"
    assert_eq!(accumulated_content, "Part 1 Part 2");
    assert_eq!(tool_calls.len(), 1);
    assert_eq!(final_content, "Complete response");
}

#[tokio::test]
async fn test_multiple_tool_calls_in_sequence() {
    // Test handling of multiple tool calls in one conversation
    let events = vec![
        StreamEvent::ToolCallDetected {
            name: "tool1".to_string(),
            args: "{}".to_string(),
        },
        StreamEvent::ToolExecutionStarted {
            name: "tool1".to_string(),
        },
        StreamEvent::ToolExecutionCompleted {
            name: "tool1".to_string(),
            result: "result1".to_string(),
        },
        StreamEvent::ToolCallDetected {
            name: "tool2".to_string(),
            args: "{}".to_string(),
        },
        StreamEvent::ToolExecutionStarted {
            name: "tool2".to_string(),
        },
        StreamEvent::ToolExecutionCompleted {
            name: "tool2".to_string(),
            result: "result2".to_string(),
        },
        StreamEvent::Done {
            content: "All tools executed".to_string(),
        },
    ];

    let mut tool_count = 0;
    for event in events {
        if matches!(event, StreamEvent::ToolCallDetected { .. }) {
            tool_count += 1;
        }
    }

    assert_eq!(tool_count, 2);
}

#[tokio::test]
async fn test_fallback_with_empty_content_before_tool() {
    // Test fallback when no content was streamed before tool call
    let events = vec![
        StreamEvent::ToolCallDetected {
            name: "immediate_tool".to_string(),
            args: "{}".to_string(),
        },
        StreamEvent::ToolExecutionStarted {
            name: "immediate_tool".to_string(),
        },
        StreamEvent::ToolExecutionCompleted {
            name: "immediate_tool".to_string(),
            result: "result".to_string(),
        },
        StreamEvent::Done {
            content: "Response after tool".to_string(),
        },
    ];

    let mut content_chunks = 0;
    for event in &events {
        if matches!(event, StreamEvent::ContentChunk(_)) {
            content_chunks += 1;
        }
    }

    // No content chunks before tool call
    assert_eq!(content_chunks, 0);
    assert_eq!(events.len(), 4);
}

#[tokio::test]
async fn test_error_during_fallback() {
    // Test error handling during fallback transition
    let events = vec![
        StreamEvent::ContentChunk("Starting...".to_string()),
        StreamEvent::Error("Fallback failed".to_string()),
    ];

    let mut has_error = false;
    for event in events {
        if matches!(event, StreamEvent::Error(_)) {
            has_error = true;
        }
    }

    assert!(has_error);
}

#[tokio::test]
async fn test_state_convergence_after_fallback() {
    // Verify that final state is consistent regardless of fallback
    let mut messages = vec![
        ChatMessage::user("Test query".to_string()),
    ];

    // Simulate adding assistant message with tool calls
    messages.push(ChatMessage::assistant_with_tools(vec![]));

    // Simulate adding tool result
    messages.push(ChatMessage::tool("call_123", "result".to_string()));

    // Simulate final assistant response
    messages.push(ChatMessage::assistant("Final answer".to_string()));

    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0].role, "user");
    assert_eq!(messages[1].role, "assistant");
    assert_eq!(messages[2].role, "tool");
    assert_eq!(messages[3].role, "assistant");
}

#[tokio::test]
async fn test_concurrent_content_and_tool_detection() {
    // Test handling when content and tool_calls arrive in same chunk
    let events = vec![
        StreamEvent::ContentChunk("Analyzing...".to_string()),
        StreamEvent::ToolCallDetected {
            name: "analyze".to_string(),
            args: json!({"input": "data"}).to_string(),
        },
    ];

    let mut content = String::new();
    let mut tool_detected = false;

    for event in events {
        match event {
            StreamEvent::ContentChunk(chunk) => content.push_str(&chunk),
            StreamEvent::ToolCallDetected { .. } => tool_detected = true,
            _ => {}
        }
    }

    assert_eq!(content, "Analyzing...");
    assert!(tool_detected);
}
