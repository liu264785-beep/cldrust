//! Error handling tests for ConversationEngine

use claude_code_rs::{
    api::{ChatMessage, ToolCall, ToolCallFunction},
    mcp::tools::ToolRegistry,
};

#[test]
fn test_chat_message_constructors() {
    // Test user message
    let user_msg = ChatMessage::user("Hello");
    assert_eq!(user_msg.role, "user");
    assert_eq!(user_msg.content, Some("Hello".to_string()));
    assert!(user_msg.tool_calls.is_none());
    assert!(user_msg.tool_call_id.is_none());

    // Test assistant message
    let assistant_msg = ChatMessage::assistant("Hi there");
    assert_eq!(assistant_msg.role, "assistant");
    assert_eq!(assistant_msg.content, Some("Hi there".to_string()));
    assert!(assistant_msg.tool_calls.is_none());

    // Test system message
    let system_msg = ChatMessage::system("System prompt");
    assert_eq!(system_msg.role, "system");
    assert_eq!(system_msg.content, Some("System prompt".to_string()));

    // Test tool message
    let tool_msg = ChatMessage::tool("call_123", "Tool result");
    assert_eq!(tool_msg.role, "tool");
    assert_eq!(tool_msg.content, Some("Tool result".to_string()));
    assert_eq!(tool_msg.tool_call_id, Some("call_123".to_string()));
}

#[test]
fn test_tool_call_structure() {
    let tool_call = ToolCall {
        id: "call_abc".to_string(),
        r#type: "function".to_string(),
        function: ToolCallFunction {
            name: "get_weather".to_string(),
            arguments: r#"{"location": "San Francisco"}"#.to_string(),
        },
    };

    assert_eq!(tool_call.id, "call_abc");
    assert_eq!(tool_call.r#type, "function");
    assert_eq!(tool_call.function.name, "get_weather");

    // Verify arguments can be parsed
    let args: serde_json::Value = serde_json::from_str(&tool_call.function.arguments).unwrap();
    assert_eq!(args["location"], "San Francisco");
}

#[test]
fn test_tool_call_with_invalid_json() {
    let tool_call = ToolCall {
        id: "call_xyz".to_string(),
        r#type: "function".to_string(),
        function: ToolCallFunction {
            name: "test_tool".to_string(),
            arguments: "{ invalid json }".to_string(),
        },
    };

    // Verify that parsing invalid JSON fails
    let result = serde_json::from_str::<serde_json::Value>(&tool_call.function.arguments);
    assert!(result.is_err());
}

#[tokio::test]
async fn test_tool_registry_execute_nonexistent() {
    let registry = ToolRegistry::new();
    let params = serde_json::json!({});

    let result = registry.execute("nonexistent_tool", params).await;
    assert!(result.is_err());
}

#[test]
fn test_chat_message_with_tool_calls() {
    let tool_calls = vec![
        ToolCall {
            id: "call_1".to_string(),
            r#type: "function".to_string(),
            function: ToolCallFunction {
                name: "tool_a".to_string(),
                arguments: "{}".to_string(),
            },
        },
        ToolCall {
            id: "call_2".to_string(),
            r#type: "function".to_string(),
            function: ToolCallFunction {
                name: "tool_b".to_string(),
                arguments: r#"{"param": "value"}"#.to_string(),
            },
        },
    ];

    let msg = ChatMessage::assistant_with_tools(tool_calls.clone());
    assert_eq!(msg.role, "assistant");
    assert!(msg.content.is_none());
    assert_eq!(msg.tool_calls.as_ref().unwrap().len(), 2);
    assert_eq!(msg.tool_calls.as_ref().unwrap()[0].id, "call_1");
    assert_eq!(msg.tool_calls.as_ref().unwrap()[1].id, "call_2");
}

#[test]
fn test_empty_message_content() {
    let msg = ChatMessage::user("");
    assert_eq!(msg.content, Some("".to_string()));

    let msg2 = ChatMessage::assistant("");
    assert_eq!(msg2.content, Some("".to_string()));
}

#[test]
fn test_message_role_validation() {
    // Test that all role types are correctly set
    let roles = vec![
        (ChatMessage::user("test"), "user"),
        (ChatMessage::assistant("test"), "assistant"),
        (ChatMessage::system("test"), "system"),
        (ChatMessage::tool("id", "test"), "tool"),
    ];

    for (msg, expected_role) in roles {
        assert_eq!(msg.role, expected_role);
    }
}

#[test]
fn test_tool_call_with_empty_arguments() {
    let tool_call = ToolCall {
        id: "call_empty".to_string(),
        r#type: "function".to_string(),
        function: ToolCallFunction {
            name: "no_args_tool".to_string(),
            arguments: "{}".to_string(),
        },
    };

    // Empty object should parse successfully
    let args: serde_json::Value = serde_json::from_str(&tool_call.function.arguments).unwrap();
    assert!(args.is_object());
    assert_eq!(args.as_object().unwrap().len(), 0);
}

#[test]
fn test_tool_call_with_complex_arguments() {
    let tool_call = ToolCall {
        id: "call_complex".to_string(),
        r#type: "function".to_string(),
        function: ToolCallFunction {
            name: "complex_tool".to_string(),
            arguments: r#"{"nested": {"key": "value"}, "array": [1, 2, 3], "bool": true}"#.to_string(),
        },
    };

    let args: serde_json::Value = serde_json::from_str(&tool_call.function.arguments).unwrap();
    assert_eq!(args["nested"]["key"], "value");
    assert_eq!(args["array"][0], 1);
    assert_eq!(args["bool"], true);
}


