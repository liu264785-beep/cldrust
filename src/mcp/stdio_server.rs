//! MCP Stdio Server - Production-ready MCP server over stdio
//!
//! Implements the Model Context Protocol (MCP) over stdin/stdout.
//! Can be launched by external clients (CoPaw, Claude Code) via stdio transport.
//!
//! ## Protocol Flow:
//! 1. Client sends JSON-RPC 2.0 messages via stdin (Content-Length header format)
//! 2. Server responds via stdout (same format)
//! 3. Logs go to stderr (never stdout)
//!
//! ## Usage:
//! ```bash
//! claude-code mcp serve
//! ```

use crate::api::{ApiClient, ChatMessage, ConversationEngine, ToolDefinition};
use crate::config::Settings;
use crate::mcp::McpMessage;
use crate::mcp::tools::ToolRegistry;
use anyhow::Result;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;

/// MCP Server running over stdio
pub struct McpStdioServer {
    name: String,
    version: String,
    settings: Settings,
    tool_registry: Arc<ToolRegistry>,
}

impl McpStdioServer {
    /// Create a new MCP stdio server
    pub fn new(settings: Settings) -> Self {
        Self {
            name: "cldrust-worker".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            settings,
            tool_registry: Arc::new(ToolRegistry::new()),
        }
    }

    /// Run the server (main loop)
    pub async fn run(&self) -> Result<()> {
        // Register built-in tools
        self.tool_registry.register_builtin_tools().await;

        eprintln!("[cldrust] MCP stdio server starting...");
        eprintln!("[cldrust] Protocol version: 2024-11-05");

        let stdin = tokio::io::stdin();
        let stdout = tokio::io::stdout();
        let mut reader = BufReader::new(stdin);
        let mut writer = stdout;

        loop {
            // Read Content-Length header
            let mut content_length: usize = 0;
            let mut header_line = String::new();

            loop {
                header_line.clear();
                let bytes_read = reader.read_line(&mut header_line).await?;
                if bytes_read == 0 {
                    // EOF
                    eprintln!("[cldrust] stdin closed, exiting");
                    return Ok(());
                }

                let line = header_line.trim();
                if line.is_empty() {
                    // Empty line = end of headers
                    break;
                }

                if let Some(len_str) = line.strip_prefix("Content-Length:") {
                    content_length = len_str.trim().parse().unwrap_or(0);
                } else if let Some(len_str) = line.strip_prefix("Content-Length :") {
                    // Some clients add a space before colon
                    content_length = len_str.trim().parse().unwrap_or(0);
                }
            }

            if content_length == 0 {
                continue;
            }

            // Read body
            let mut buffer = vec![0u8; content_length];
            reader.read_exact(&mut buffer).await?;
            let content = String::from_utf8_lossy(&buffer);

            // Parse JSON-RPC message
            let message: McpMessage = match serde_json::from_str(&content) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("[cldrust] Failed to parse message: {}", e);
                    let error_response = McpMessage::error_response(0, -32700, "Parse error");
                    self.write_message(&mut writer, &error_response).await?;
                    continue;
                }
            };

            eprintln!("[cldrust] Received: method={:?} id={:?}", message.method, message.id);

            // Handle message
            let response = self.handle_message(message).await;

            // Write response
            self.write_message(&mut writer, &response).await?;
        }
    }

    /// Write a message to stdout with Content-Length header
    async fn write_message(&self, writer: &mut (impl AsyncWriteExt + Unpin), message: &McpMessage) -> Result<()> {
        let json = serde_json::to_string(message)?;
        let header = format!("Content-Length: {}\r\n\r\n", json.len());
        writer.write_all(header.as_bytes()).await?;
        writer.write_all(json.as_bytes()).await?;
        writer.flush().await?;
        eprintln!("[cldrust] Sent response: id={:?}", message.id);
        Ok(())
    }

    /// Handle an incoming MCP message
    async fn handle_message(&self, message: McpMessage) -> McpMessage {
        let id = message.id.unwrap_or(0);

        match message.method.as_deref() {
            Some("initialize") => self.handle_initialize(id, message.params).await,
            Some("initialized") => {
                // Notification, no response needed but we return empty success
                McpMessage::response(id, serde_json::json!({}))
            }
            Some("notifications/initialized") => {
                // Standard initialized notification
                McpMessage::response(id, serde_json::json!({}))
            }
            Some("tools/list") => self.handle_tools_list(id).await,
            Some("tools/call") => self.handle_tools_call(id, message.params).await,
            Some("ping") => McpMessage::response(id, serde_json::json!({"status": "ok"})),
            Some("shutdown") => {
                eprintln!("[cldrust] Shutdown requested");
                McpMessage::response(id, serde_json::json!({"status": "shutting down"}))
            }
            _ => McpMessage::error_response(id, -32601, "Method not found"),
        }
    }

    /// Handle initialize request
    async fn handle_initialize(&self, id: i64, _params: Option<serde_json::Value>) -> McpMessage {
        eprintln!("[cldrust] Client initializing...");

        McpMessage::response(id, serde_json::json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": {
                    "listChanged": false
                }
            },
            "serverInfo": {
                "name": self.name,
                "version": self.version
            }
        }))
    }

    /// Handle tools/list request
    async fn handle_tools_list(&self, id: i64) -> McpMessage {
        let tools = vec![
            McpToolInfo {
                name: "run_job".to_string(),
                description: "Execute an AI job with tool support (Bash/Read/Write/Edit)".to_string(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "job_id": {
                            "type": "string",
                            "description": "Unique job identifier"
                        },
                        "prompt": {
                            "type": "string",
                            "description": "The task prompt for the AI"
                        },
                        "cwd": {
                            "type": "string",
                            "description": "Working directory for tool execution"
                        },
                        "model": {
                            "type": "string",
                            "description": "Model to use (sonnet, opus, haiku, or custom)",
                            "default": "sonnet"
                        },
                        "timeout_seconds": {
                            "type": "integer",
                            "description": "Job timeout in seconds",
                            "default": 300
                        },
                        "max_iterations": {
                            "type": "integer",
                            "description": "Maximum tool call iterations",
                            "default": 20
                        },
                        "allowed_tools": {
                            "type": "array",
                            "items": {"type": "string"},
                            "description": "List of allowed tools (empty = all)"
                        }
                    },
                    "required": ["job_id", "prompt"]
                }),
            },
            McpToolInfo {
                name: "bash".to_string(),
                description: "Execute a shell command".to_string(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "Command to execute"
                        },
                        "cwd": {
                            "type": "string",
                            "description": "Working directory"
                        },
                        "timeout": {
                            "type": "integer",
                            "description": "Timeout in seconds",
                            "default": 60
                        }
                    },
                    "required": ["command"]
                }),
            },
            McpToolInfo {
                name: "read".to_string(),
                description: "Read file contents".to_string(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "Path to the file"
                        }
                    },
                    "required": ["file_path"]
                }),
            },
            McpToolInfo {
                name: "write".to_string(),
                description: "Write content to a file".to_string(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "Path to the file"
                        },
                        "content": {
                            "type": "string",
                            "description": "Content to write"
                        }
                    },
                    "required": ["file_path", "content"]
                }),
            },
            McpToolInfo {
                name: "edit".to_string(),
                description: "Edit a file by replacing specific text".to_string(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "Path to the file"
                        },
                        "old_text": {
                            "type": "string",
                            "description": "Text to find"
                        },
                        "new_text": {
                            "type": "string",
                            "description": "Text to replace with"
                        }
                    },
                    "required": ["file_path", "old_text", "new_text"]
                }),
            },
        ];

        McpMessage::response(id, serde_json::json!({
            "tools": tools
        }))
    }

    /// Handle tools/call request
    async fn handle_tools_call(&self, id: i64, params: Option<serde_json::Value>) -> McpMessage {
        let params = match params {
            Some(p) => p,
            None => return McpMessage::error_response(id, -32602, "Missing parameters"),
        };

        let tool_name = match params.get("name").and_then(|n| n.as_str()) {
            Some(n) => n,
            None => return McpMessage::error_response(id, -32602, "Missing tool name"),
        };

        let arguments = params.get("arguments").cloned().unwrap_or(serde_json::json!({}));

        eprintln!("[cldrust] Tool call: {} with {:?}", tool_name, arguments);

        let result = match tool_name {
            "run_job" => self.execute_run_job(arguments).await,
            "bash" => self.execute_bash(arguments).await,
            "read" => self.execute_read(arguments).await,
            "write" => self.execute_write(arguments).await,
            "edit" => self.execute_edit(arguments).await,
            _ => Err(format!("Unknown tool: {}", tool_name)),
        };

        match result {
            Ok(output) => McpMessage::response(id, serde_json::json!({
                "content": [{
                    "type": "text",
                    "text": serde_json::to_string(&output).unwrap_or_default()
                }]
            })),
            Err(e) => McpMessage::error_response(id, -32000, &e),
        }
    }

    /// Execute run_job tool
    async fn execute_run_job(&self, params: serde_json::Value) -> Result<serde_json::Value, String> {
        let job_id = params.get("job_id")
            .and_then(|v| v.as_str())
            .ok_or("Missing job_id")?
            .to_string();

        let prompt = params.get("prompt")
            .and_then(|v| v.as_str())
            .ok_or("Missing prompt")?
            .to_string();

        let cwd = params.get("cwd")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        let model = params.get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("sonnet")
            .to_string();

        let timeout_seconds = params.get("timeout_seconds")
            .and_then(|v| v.as_u64())
            .unwrap_or(300);

        let max_iterations = params.get("max_iterations")
            .and_then(|v| v.as_u64())
            .unwrap_or(20) as usize;

        let allowed_tools: Vec<String> = params.get("allowed_tools")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();

        let start_time = Instant::now();

        // Build settings with model
        let mut job_settings = self.settings.clone();
        job_settings.model = model.clone();

        // Create API client
        let client = ApiClient::new(job_settings);

        if client.get_api_key().is_none() {
            return Err("API key not configured. Set DEEPSEEK_API_KEY or ANTHROPIC_API_KEY.".to_string());
        }

        // Create tool registry
        let tool_registry = Arc::new(ToolRegistry::new());
        tool_registry.register_builtin_tools().await;

        // Build messages
        let messages = vec![ChatMessage::user(&prompt)];

        // Get tool definitions
        let tools = self.get_tool_definitions(&allowed_tools);

        // Create cancellation channel
        let (_cancel_tx, cancel_rx) = watch::channel(false);

        // Create engine
        let engine = ConversationEngine::with_tools(client, tool_registry)
            .with_cancellation(cancel_rx);

        // Execute with timeout
        let timeout_duration = Duration::from_secs(timeout_seconds);

        let result = tokio::time::timeout(
            timeout_duration,
            engine.execute_conversation(messages, tools, max_iterations)
        ).await;

        match result {
            Ok(Ok((final_text, _))) => {
                Ok(serde_json::json!({
                    "job_id": job_id,
                    "status": "success",
                    "final_text": final_text,
                    "duration_ms": start_time.elapsed().as_millis() as u64
                }))
            }
            Ok(Err(e)) => {
                Ok(serde_json::json!({
                    "job_id": job_id,
                    "status": "error",
                    "error": e,
                    "duration_ms": start_time.elapsed().as_millis() as u64
                }))
            }
            Err(_) => {
                Ok(serde_json::json!({
                    "job_id": job_id,
                    "status": "timeout",
                    "error": format!("Job timed out after {} seconds", timeout_seconds),
                    "duration_ms": start_time.elapsed().as_millis() as u64
                }))
            }
        }
    }

    /// Get tool definitions for job execution
    fn get_tool_definitions(&self, allowed_tools: &[String]) -> Vec<ToolDefinition> {
        let mut definitions = Vec::new();

        if allowed_tools.is_empty() || allowed_tools.contains(&"bash".to_string()) {
            definitions.push(ToolDefinition::new(
                "bash",
                "Execute a shell command",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "command": {"type": "string", "description": "Command to execute"},
                        "timeout": {"type": "integer", "description": "Timeout in seconds"}
                    },
                    "required": ["command"]
                }),
            ));
        }

        if allowed_tools.is_empty() || allowed_tools.contains(&"read".to_string()) {
            definitions.push(ToolDefinition::new(
                "read",
                "Read file contents",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {"type": "string", "description": "Path to file"}
                    },
                    "required": ["file_path"]
                }),
            ));
        }

        if allowed_tools.is_empty() || allowed_tools.contains(&"write".to_string()) {
            definitions.push(ToolDefinition::new(
                "write",
                "Write content to file",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {"type": "string", "description": "Path to file"},
                        "content": {"type": "string", "description": "Content to write"}
                    },
                    "required": ["file_path", "content"]
                }),
            ));
        }

        if allowed_tools.is_empty() || allowed_tools.contains(&"edit".to_string()) {
            definitions.push(ToolDefinition::new(
                "edit",
                "Edit file by replacing text",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": {"type": "string", "description": "Path to file"},
                        "old_text": {"type": "string", "description": "Text to find"},
                        "new_text": {"type": "string", "description": "Replacement text"}
                    },
                    "required": ["file_path", "old_text", "new_text"]
                }),
            ));
        }

        definitions
    }

    /// Execute bash tool
    async fn execute_bash(&self, params: serde_json::Value) -> Result<serde_json::Value, String> {
        let command = params.get("command")
            .and_then(|v| v.as_str())
            .ok_or("Missing command")?;

        let cwd = params.get("cwd")
            .and_then(|v| v.as_str())
            .map(PathBuf::from);

        let timeout_secs = params.get("timeout")
            .and_then(|v| v.as_u64())
            .unwrap_or(60);

        // Platform-aware shell invocation
        let (shell, flag) = if cfg!(target_os = "windows") {
            ("cmd.exe", "/C")
        } else {
            ("sh", "-c")
        };

        let mut cmd = tokio::process::Command::new(shell);
        cmd.arg(flag).arg(command);
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());

        if let Some(ref dir) = cwd {
            cmd.current_dir(dir);
        }

        let timeout_duration = Duration::from_secs(timeout_secs);

        let result = tokio::time::timeout(
            timeout_duration,
            cmd.output()
        ).await;

        match result {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).to_string();
                let exit_code = output.status.code().unwrap_or(-1);

                Ok(serde_json::json!({
                    "success": output.status.success(),
                    "exit_code": exit_code,
                    "stdout": stdout,
                    "stderr": stderr
                }))
            }
            Ok(Err(e)) => Err(format!("Failed to execute command: {}", e)),
            Err(_) => Err(format!("Command timed out after {} seconds", timeout_secs)),
        }
    }

    /// Execute read tool
    async fn execute_read(&self, params: serde_json::Value) -> Result<serde_json::Value, String> {
        let file_path = params.get("file_path")
            .and_then(|v| v.as_str())
            .ok_or("Missing file_path")?;

        let path = PathBuf::from(file_path);

        if !path.exists() {
            return Err(format!("File not found: {}", file_path));
        }

        let content = tokio::fs::read_to_string(&path)
            .await
            .map_err(|e| format!("Failed to read file: {}", e))?;

        Ok(serde_json::json!({
            "success": true,
            "path": file_path,
            "content": content
        }))
    }

    /// Execute write tool
    async fn execute_write(&self, params: serde_json::Value) -> Result<serde_json::Value, String> {
        let file_path = params.get("file_path")
            .and_then(|v| v.as_str())
            .ok_or("Missing file_path")?;

        let content = params.get("content")
            .and_then(|v| v.as_str())
            .ok_or("Missing content")?;

        let path = PathBuf::from(file_path);

        // Create parent directories if needed
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| format!("Failed to create directory: {}", e))?;
        }

        tokio::fs::write(&path, content)
            .await
            .map_err(|e| format!("Failed to write file: {}", e))?;

        Ok(serde_json::json!({
            "success": true,
            "path": file_path
        }))
    }

    /// Execute edit tool
    async fn execute_edit(&self, params: serde_json::Value) -> Result<serde_json::Value, String> {
        let file_path = params.get("file_path")
            .and_then(|v| v.as_str())
            .ok_or("Missing file_path")?;

        let old_text = params.get("old_text")
            .and_then(|v| v.as_str())
            .ok_or("Missing old_text")?;

        let new_text = params.get("new_text")
            .and_then(|v| v.as_str())
            .ok_or("Missing new_text")?;

        let path = PathBuf::from(file_path);

        if !path.exists() {
            return Err(format!("File not found: {}", file_path));
        }

        let content = tokio::fs::read_to_string(&path)
            .await
            .map_err(|e| format!("Failed to read file: {}", e))?;

        if !content.contains(old_text) {
            return Err("old_text not found in file".to_string());
        }

        let new_content = content.replace(old_text, new_text);

        tokio::fs::write(&path, new_content)
            .await
            .map_err(|e| format!("Failed to write file: {}", e))?;

        Ok(serde_json::json!({
            "success": true,
            "path": file_path
        }))
    }
}

/// Tool info for MCP tools/list response
#[derive(Debug, Clone, Serialize)]
struct McpToolInfo {
    name: String,
    description: String,
    input_schema: serde_json::Value,
}

/// Run MCP stdio server
pub async fn run_mcp_stdio_server() -> Result<()> {
    let settings = Settings::load()?;
    let server = McpStdioServer::new(settings);
    server.run().await
}
