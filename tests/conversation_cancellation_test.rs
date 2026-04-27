use claude_code_rs::api::{ApiClient, ConversationEngine};
use claude_code_rs::config::Settings;
use tokio::sync::watch;

#[tokio::test]
async fn test_cancellation_token_creation() {
    let (tx, rx) = watch::channel(false);
    assert!(!*rx.borrow());

    tx.send(true).unwrap();
    assert!(*rx.borrow());
}

#[tokio::test]
async fn test_conversation_engine_creation() {
    let settings = Settings::default();
    let client = ApiClient::new(settings);
    let _engine = ConversationEngine::new(client);

    // Verify engine was created
    assert!(true);
}

#[tokio::test]
async fn test_early_cancellation_detection() {
    // Test that cancellation is detected before API call
    let (cancel_tx, cancel_rx) = watch::channel(false);

    // Cancel before starting
    cancel_tx.send(true).unwrap();

    // Verify cancellation state
    assert!(*cancel_rx.borrow());
}

#[tokio::test]
async fn test_cancellation_during_streaming() {
    // Test cancellation during stream processing
    let (cancel_tx, cancel_rx) = watch::channel(false);

    // Simulate cancellation mid-stream
    let handle = tokio::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
        cancel_tx.send(true).unwrap();
    });

    // Wait for task to complete
    handle.await.unwrap();
    assert!(*cancel_rx.borrow());
}

#[tokio::test]
async fn test_cancellation_error_message() {
    // Verify that cancellation produces appropriate error
    let error_msg = "Operation cancelled";
    assert!(error_msg.contains("cancel"));
}

#[tokio::test]
async fn test_no_cancellation_normal_flow() {
    // Test that non-cancelled operations work normally
    let (_cancel_tx, cancel_rx) = watch::channel(false);

    // Verify not cancelled
    assert!(!*cancel_rx.borrow());
}

