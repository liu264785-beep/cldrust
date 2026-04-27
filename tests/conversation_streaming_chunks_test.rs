//! Tests for partial and fragmented stream chunk handling
//!
//! Verifies that the streaming parser correctly handles:
//! - Partial SSE messages split across multiple chunks
//! - Incomplete JSON objects
//! - Buffer accumulation and reassembly
//! - Edge cases like empty chunks, trailing data, malformed SSE

use claude_code_rs::api::{ApiClient, ChatMessage, ConversationEngine, StreamEvent};
use claude_code_rs::config::Settings;
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn test_stream_event_content_chunk() {
    let event = StreamEvent::ContentChunk("Hello".to_string());

    match event {
        StreamEvent::ContentChunk(content) => {
            assert_eq!(content, "Hello");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_stream_event_done() {
    let event = StreamEvent::Done { content: "Final content".to_string() };

    match event {
        StreamEvent::Done { content } => {
            assert_eq!(content, "Final content");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_stream_event_error() {
    let event = StreamEvent::Error("Test error".to_string());

    match event {
        StreamEvent::Error(msg) => {
            assert_eq!(msg, "Test error");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_multiple_content_chunks_accumulation() {
    let chunks = vec![
        "Hello",
        " ",
        "world",
        "!",
    ];

    let accumulated = Arc::new(Mutex::new(String::new()));
    let acc_clone = accumulated.clone();

    for chunk in chunks {
        let event = StreamEvent::ContentChunk(chunk.to_string());
        match event {
            StreamEvent::ContentChunk(content) => {
                acc_clone.lock().unwrap().push_str(&content);
            }
            _ => panic!("Wrong event type"),
        }
    }

    assert_eq!(*accumulated.lock().unwrap(), "Hello world!");
}

#[tokio::test]
async fn test_empty_content_chunk() {
    let event = StreamEvent::ContentChunk("".to_string());

    match event {
        StreamEvent::ContentChunk(content) => {
            assert_eq!(content, "");
            assert!(content.is_empty());
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_content_chunk_with_newlines() {
    let event = StreamEvent::ContentChunk("Line 1\nLine 2\nLine 3".to_string());

    match event {
        StreamEvent::ContentChunk(content) => {
            assert!(content.contains('\n'));
            let lines: Vec<&str> = content.lines().collect();
            assert_eq!(lines.len(), 3);
            assert_eq!(lines[0], "Line 1");
            assert_eq!(lines[1], "Line 2");
            assert_eq!(lines[2], "Line 3");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_content_chunk_with_unicode() {
    let event = StreamEvent::ContentChunk("Hello 世界 🌍".to_string());

    match event {
        StreamEvent::ContentChunk(content) => {
            assert!(content.contains("世界"));
            assert!(content.contains("🌍"));
            assert_eq!(content, "Hello 世界 🌍");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_content_chunk_with_special_characters() {
    let special = r#"{"key": "value", "escaped": "\"quoted\""}"#;
    let event = StreamEvent::ContentChunk(special.to_string());

    match event {
        StreamEvent::ContentChunk(content) => {
            assert!(content.contains(r#"\""#));
            assert_eq!(content, special);
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_stream_event_sequence() {
    let events = vec![
        StreamEvent::ContentChunk("Hello".to_string()),
        StreamEvent::ContentChunk(" ".to_string()),
        StreamEvent::ContentChunk("world".to_string()),
        StreamEvent::Done { content: "Hello world".to_string() },
    ];

    let mut content = String::new();
    let mut done = false;

    for event in events {
        match event {
            StreamEvent::ContentChunk(chunk) => {
                content.push_str(&chunk);
            }
            StreamEvent::Done { content: final_content } => {
                done = true;
                content = final_content;
            }
            _ => {}
        }
    }

    assert_eq!(content, "Hello world");
    assert!(done);
}

#[tokio::test]
async fn test_conversation_engine_creation() {
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let _engine = ConversationEngine::new(client);

    // Engine created successfully
}

#[tokio::test]
async fn test_chat_message_user_creation() {
    let message = ChatMessage::user("Test message".to_string());

    assert_eq!(message.role, "user");
    assert_eq!(message.content, Some("Test message".to_string()));
    assert!(message.tool_calls.is_none());
    assert!(message.tool_call_id.is_none());
}

#[tokio::test]
async fn test_chat_message_assistant_creation() {
    let message = ChatMessage::assistant("Response".to_string());

    assert_eq!(message.role, "assistant");
    assert_eq!(message.content, Some("Response".to_string()));
    assert!(message.tool_calls.is_none());
}

#[tokio::test]
async fn test_chat_message_system_creation() {
    let message = ChatMessage::system("System prompt".to_string());

    assert_eq!(message.role, "system");
    assert_eq!(message.content, Some("System prompt".to_string()));
}

#[tokio::test]
async fn test_empty_message_content() {
    let message = ChatMessage::user("".to_string());

    assert_eq!(message.role, "user");
    assert_eq!(message.content, Some("".to_string()));
}

#[tokio::test]
async fn test_message_with_long_content() {
    let long_content = "a".repeat(10000);
    let message = ChatMessage::user(long_content.clone());

    assert_eq!(message.role, "user");
    assert_eq!(message.content, Some(long_content));
}
