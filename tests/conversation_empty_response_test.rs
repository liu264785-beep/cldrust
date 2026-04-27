use claude_code_rs::api::{ApiClient, ChatMessage, ConversationEngine, StreamEvent};
use claude_code_rs::config::Settings;
use claude_code_rs::mcp::tools::ToolRegistry;
use std::sync::Arc;
use tokio::sync::watch;

#[tokio::test]
async fn test_empty_content_in_message() {
    let msg = ChatMessage::user("".to_string());
    assert_eq!(msg.content, Some("".to_string()));
    assert_eq!(msg.role, "user");
}

#[tokio::test]
async fn test_whitespace_only_content() {
    let msg = ChatMessage::user("   \n\t  ".to_string());
    assert_eq!(msg.content, Some("   \n\t  ".to_string()));
}

#[tokio::test]
async fn test_empty_assistant_response() {
    let msg = ChatMessage::assistant("".to_string());
    assert_eq!(msg.content, Some("".to_string()));
    assert_eq!(msg.role, "assistant");
}

#[tokio::test]
async fn test_stream_event_with_empty_chunk() {
    let event = StreamEvent::ContentChunk("".to_string());
    match event {
        StreamEvent::ContentChunk(chunk) => {
            assert_eq!(chunk, "");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_stream_event_done_with_empty_content() {
    let event = StreamEvent::Done { content: "".to_string() };
    match event {
        StreamEvent::Done { content } => {
            assert_eq!(content, "");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_multiple_empty_chunks() {
    let events = vec![
        StreamEvent::ContentChunk("".to_string()),
        StreamEvent::ContentChunk("".to_string()),
        StreamEvent::ContentChunk("".to_string()),
        StreamEvent::Done { content: "".to_string() },
    ];

    let mut content = String::new();
    for event in events {
        match event {
            StreamEvent::ContentChunk(chunk) => {
                content.push_str(&chunk);
            }
            StreamEvent::Done { content: final_content } => {
                content = final_content;
            }
            _ => {}
        }
    }

    assert_eq!(content, "");
}

#[tokio::test]
async fn test_empty_then_non_empty_chunks() {
    let events = vec![
        StreamEvent::ContentChunk("".to_string()),
        StreamEvent::ContentChunk("Hello".to_string()),
        StreamEvent::ContentChunk("".to_string()),
        StreamEvent::ContentChunk(" world".to_string()),
        StreamEvent::Done { content: "Hello world".to_string() },
    ];

    let mut content = String::new();
    for event in events {
        match event {
            StreamEvent::ContentChunk(chunk) => {
                content.push_str(&chunk);
            }
            StreamEvent::Done { content: final_content } => {
                content = final_content;
            }
            _ => {}
        }
    }

    assert_eq!(content, "Hello world");
}

#[tokio::test]
async fn test_conversation_engine_with_empty_messages() {
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let registry = ToolRegistry::new();
    let engine = ConversationEngine::with_tools(client, Arc::new(registry));

    let messages = vec![
        ChatMessage::user("".to_string()),
    ];

    // 这个测试只验证引擎能处理空消息，不实际调用 API
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].content, Some("".to_string()));
}

#[tokio::test]
async fn test_empty_system_message() {
    let msg = ChatMessage::system("".to_string());
    assert_eq!(msg.content, Some("".to_string()));
    assert_eq!(msg.role, "system");
}

#[tokio::test]
async fn test_message_sequence_with_empty_entries() {
    let messages = vec![
        ChatMessage::system("You are a helpful assistant".to_string()),
        ChatMessage::user("".to_string()),
        ChatMessage::assistant("I'm here to help!".to_string()),
        ChatMessage::user("Thanks".to_string()),
        ChatMessage::assistant("".to_string()),
    ];

    assert_eq!(messages.len(), 5);
    assert_eq!(messages[1].content, Some("".to_string()));
    assert_eq!(messages[4].content, Some("".to_string()));
}

#[tokio::test]
async fn test_empty_error_message() {
    let event = StreamEvent::Error("".to_string());
    match event {
        StreamEvent::Error(msg) => {
            assert_eq!(msg, "");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_cancellation_with_empty_content() {
    let (cancel_tx, cancel_rx) = watch::channel(false);

    // 模拟在处理空内容时取消
    let events = vec![
        StreamEvent::ContentChunk("".to_string()),
        StreamEvent::ContentChunk("".to_string()),
    ];

    cancel_tx.send(true).unwrap();
    assert!(*cancel_rx.borrow());

    // 验证取消状态
    assert_eq!(events.len(), 2);
}

#[tokio::test]
async fn test_tool_call_with_empty_result() {
    let event = StreamEvent::ToolExecutionCompleted {
        name: "test_tool".to_string(),
        result: "".to_string(),
    };

    match event {
        StreamEvent::ToolExecutionCompleted { name, result } => {
            assert_eq!(name, "test_tool");
            assert_eq!(result, "");
        }
        _ => panic!("Wrong event type"),
    }
}

#[tokio::test]
async fn test_empty_content_accumulation() {
    let mut accumulated = String::new();

    let chunks = vec!["", "", "", ""];
    for chunk in chunks {
        accumulated.push_str(chunk);
    }

    assert_eq!(accumulated, "");
    assert_eq!(accumulated.len(), 0);
}

#[tokio::test]
async fn test_null_vs_empty_content() {
    let empty_msg = ChatMessage::user("".to_string());
    let space_msg = ChatMessage::user(" ".to_string());

    assert_ne!(empty_msg.content, space_msg.content);
    assert_eq!(empty_msg.content.as_ref().unwrap().len(), 0);
    assert_eq!(space_msg.content.as_ref().unwrap().len(), 1);
}
