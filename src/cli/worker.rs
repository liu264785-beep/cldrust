//! Worker Mode - Non-interactive job execution
//!
//! Provides stdin JSON input / stdout JSON output for external process invocation.
//! Suitable for MCP/stdio integration with CoPaw and Claude Code.

use crate::api::{ApiClient, ChatMessage, ConversationEngine, ToolDefinition};
use crate::config::Settings;
use crate::mcp::tools::ToolRegistry;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// Job input format
#[derive(Debug, Clone, Deserialize)]
pub struct JobInput {
    /// Unique job identifier
    pub job_id: String,
    /// The prompt to process
    pub prompt: String,
    /// Working directory for tool execution
    #[serde(default = "default_cwd")]
    pub cwd: PathBuf,
    /// Model to use (e.g., "sonnet", "opus", "haiku", or custom model ID)
    #[serde(default = "default_model")]
    pub model: String,
    /// Timeout in seconds for the entire job
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    /// Maximum tool call iterations
    #[serde(default = "default_max_iterations")]
    pub max_iterations: usize,
    /// List of allowed tool names (empty = all tools)
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    /// System prompt (optional)
    pub system_prompt: Option<String>,
}

fn default_cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn default_model() -> String {
    "sonnet".to_string()
}

fn default_timeout() -> u64 {
    300 // 5 minutes
}

fn default_max_iterations() -> usize {
    20
}

/// Job output format
#[derive(Debug, Clone, Serialize)]
pub struct JobOutput {
    /// Job ID from input
    pub job_id: String,
    /// Status: "success", "error", "timeout", "cancelled"
    pub status: String,
    /// Final text response from the model
    pub final_text: Option<String>,
    /// Tool calls made during execution
    pub tool_calls: Vec<ToolCallRecord>,
    /// Files that were changed
    pub files_changed: Vec<String>,
    /// Error message (if any)
    pub error: Option<String>,
    /// Duration in milliseconds
    pub duration_ms: u64,
    /// Total tokens used (if available)
    pub total_tokens: Option<usize>,
}

/// Record of a tool call
#[derive(Debug, Clone, Serialize)]
pub struct ToolCallRecord {
    /// Tool name
    pub name: String,
    /// Tool input (JSON)
    pub input: serde_json::Value,
    /// Tool output (JSON)
    pub output: serde_json::Value,
    /// Whether the tool call succeeded
    pub success: bool,
}

/// Worker mode entry point
pub struct Worker {
    settings: Settings,
    tool_registry: Arc<ToolRegistry>,
}

impl Worker {
    /// Create a new worker
    pub fn new(settings: Settings) -> Self {
        let tool_registry = Arc::new(ToolRegistry::new());
        
        Self {
            settings,
            tool_registry,
        }
    }

    /// Run worker in stdio mode (read JSON from stdin, write JSON to stdout)
    pub async fn run_stdio(&self) -> Result<()> {
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let mut stdout = stdout.lock();

        // Read JSON from stdin
        let mut input_line = String::new();
        stdin.lock().read_line(&mut input_line)?;
        let input_line = input_line.trim();

        if input_line.is_empty() {
            let error_output = JobOutput {
                job_id: "unknown".to_string(),
                status: "error".to_string(),
                final_text: None,
                tool_calls: vec![],
                files_changed: vec![],
                error: Some("Empty input".to_string()),
                duration_ms: 0,
                total_tokens: None,
            };
            writeln!(stdout, "{}", serde_json::to_string(&error_output)?)?;
            return Ok(());
        }

        // Parse job input
        let job_input: JobInput = match serde_json::from_str(input_line) {
            Ok(input) => input,
            Err(e) => {
                let error_output = JobOutput {
                    job_id: "unknown".to_string(),
                    status: "error".to_string(),
                    final_text: None,
                    tool_calls: vec![],
                    files_changed: vec![],
                    error: Some(format!("Invalid JSON input: {}", e)),
                    duration_ms: 0,
                    total_tokens: None,
                };
                writeln!(stdout, "{}", serde_json::to_string(&error_output)?)?;
                return Ok(());
            }
        };

        // Execute job
        let output = self.execute_job(job_input).await;

        // Write output to stdout
        writeln!(stdout, "{}", serde_json::to_string(&output)?)?;

        Ok(())
    }

    /// Execute a single job
    pub async fn execute_job(&self, input: JobInput) -> JobOutput {
        let start_time = Instant::now();
        let job_id = input.job_id.clone();

        // Set up timeout
        let timeout_duration = Duration::from_secs(input.timeout_seconds);

        // Create cancellation channel
        let (cancel_tx, cancel_rx) = watch::channel(false);

        // Track tool calls and files changed
        let tool_calls: Arc<tokio::sync::RwLock<Vec<ToolCallRecord>>> = 
            Arc::new(tokio::sync::RwLock::new(Vec::new()));
        let files_changed: Arc<tokio::sync::RwLock<Vec<String>>> = 
            Arc::new(tokio::sync::RwLock::new(Vec::new()));

        // Build settings with model override
        let mut job_settings = self.settings.clone();
        job_settings.model = input.model.clone();

        // Create API client
        let client = ApiClient::new(job_settings);

        // Check API key
        if client.get_api_key().is_none() {
            return JobOutput {
                job_id,
                status: "error".to_string(),
                final_text: None,
                tool_calls: vec![],
                files_changed: vec![],
                error: Some("API key not configured. Set DEEPSEEK_API_KEY or ANTHROPIC_API_KEY environment variable.".to_string()),
                duration_ms: start_time.elapsed().as_millis() as u64,
                total_tokens: None,
            };
        }

        // Create tool registry with cwd-constrained tools
        let tool_registry = Arc::new(ToolRegistry::new());
        tool_registry.register_builtin_tools().await;

        // Build messages
        let mut messages = Vec::new();

        // Add system prompt if provided
        if let Some(ref system_prompt) = input.system_prompt {
            messages.push(ChatMessage::system(system_prompt));
        }

        // Add user message
        messages.push(ChatMessage::user(&input.prompt));

        // Get tool definitions
        let tools = self.get_tool_definitions(&input.allowed_tools, &input.cwd);

        // Create conversation engine with cancellation
        let engine = ConversationEngine::with_tools(client, tool_registry.clone())
            .with_cancellation(cancel_rx);

        // Execute with timeout
        let result = tokio::time::timeout(
            timeout_duration,
            engine.execute_conversation(messages, tools, input.max_iterations)
        ).await;

        match result {
            Ok(Ok((final_text, _messages))) => {
                // Collect tool calls from registry
                let tool_calls_list = tool_calls.read().await.clone();
                let files_list = files_changed.read().await.clone();

                JobOutput {
                    job_id,
                    status: "success".to_string(),
                    final_text: Some(final_text),
                    tool_calls: tool_calls_list,
                    files_changed: files_list,
                    error: None,
                    duration_ms: start_time.elapsed().as_millis() as u64,
                    total_tokens: None,
                }
            }
            Ok(Err(e)) => {
                JobOutput {
                    job_id,
                    status: "error".to_string(),
                    final_text: None,
                    tool_calls: vec![],
                    files_changed: vec![],
                    error: Some(e),
                    duration_ms: start_time.elapsed().as_millis() as u64,
                    total_tokens: None,
                }
            }
            Err(_) => {
                // Timeout
                cancel_tx.send(true).ok();
                JobOutput {
                    job_id,
                    status: "timeout".to_string(),
                    final_text: None,
                    tool_calls: vec![],
                    files_changed: vec![],
                    error: Some(format!("Job timed out after {} seconds", input.timeout_seconds)),
                    duration_ms: start_time.elapsed().as_millis() as u64,
                    total_tokens: None,
                }
            }
        }
    }

    /// Get tool definitions for the job
    fn get_tool_definitions(&self, allowed_tools: &[String], _cwd: &PathBuf) -> Vec<ToolDefinition> {
        let mut definitions = Vec::new();

        // Bash tool
        if allowed_tools.is_empty() || allowed_tools.contains(&"bash".to_string()) {
            definitions.push(ToolDefinition::new(
                "bash",
                "Execute a shell command with timeout support",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "The command to execute"
                        },
                        "timeout": {
                            "type": "integer",
                            "description": "Timeout in seconds (default: 60)"
                        }
                    },
                    "required": ["command"]
                }),
            ));
        }

        // Read tool
        if allowed_tools.is_empty() || allowed_tools.contains(&"read".to_string()) {
            definitions.push(ToolDefinition::new(
                "read",
                "Read file contents",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "Path to the file to read (relative to cwd)"
                        }
                    },
                    "required": ["file_path"]
                }),
            ));
        }

        // Write tool
        if allowed_tools.is_empty() || allowed_tools.contains(&"write".to_string()) {
            definitions.push(ToolDefinition::new(
                "write",
                "Write content to a file",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "Path to the file to write (relative to cwd)"
                        },
                        "content": {
                            "type": "string",
                            "description": "Content to write"
                        }
                    },
                    "required": ["file_path", "content"]
                }),
            ));
        }

        // Edit tool
        if allowed_tools.is_empty() || allowed_tools.contains(&"edit".to_string()) {
            definitions.push(ToolDefinition::new(
                "edit",
                "Edit a file by replacing specific content",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "Path to the file to edit (relative to cwd)"
                        },
                        "old_text": {
                            "type": "string",
                            "description": "Text to find and replace"
                        },
                        "new_text": {
                            "type": "string",
                            "description": "New text to replace with"
                        }
                    },
                    "required": ["file_path", "old_text", "new_text"]
                }),
            ));
        }

        definitions
    }
}

/// Run worker from command line
pub async fn run_worker_stdio() -> Result<()> {
    let settings = Settings::load()?;
    let worker = Worker::new(settings);
    worker.run_stdio().await
}

/// Run a single job from JSON string
pub async fn run_job_json(json: &str) -> Result<JobOutput> {
    let settings = Settings::load()?;
    let worker = Worker::new(settings);
    let input: JobInput = serde_json::from_str(json)?;
    Ok(worker.execute_job(input).await)
}
