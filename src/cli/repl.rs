//! REPL Module - Interactive Read-Eval-Print Loop (Complete)
//!
//! Beautiful REPL interface with:
//! - Streaming API support with typewriter effect
//! - MCP tool integration
//! - Basic memory management
//! - Beautiful UI matching original Claude Code

use crate::api::{ApiClient, ChatMessage, ToolDefinition};
use crate::cli::ui;
use crate::mcp::tools::ToolRegistry;
use crate::state::AppState;
use colored::Colorize;
use std::io::{self, BufRead, Write};
use std::sync::Arc;

pub struct Repl {
    state: AppState,
    conversation_history: Vec<ChatMessage>,
    tool_registry: Arc<ToolRegistry>,
}

impl Repl {
    pub fn new(state: AppState) -> Self {
        ui::init_terminal();
        let tool_registry = Arc::new(ToolRegistry::new());

        Self {
            state,
            conversation_history: Vec::new(),
            tool_registry,
        }
    }

    pub async fn start(&mut self, initial_prompt: Option<String>) -> anyhow::Result<()> {
        ui::print_welcome();

        // Register built-in tools
        self.tool_registry.register_builtin_tools().await;

        if let Some(prompt) = initial_prompt {
            self.process_input(&prompt).await?;
        }

        let stdin = io::stdin();
        let mut stdout = io::stdout();

        loop {
            ui::print_prompt();
            stdout.flush()?;

            let mut input = String::new();
            stdin.lock().read_line(&mut input)?;
            let input = input.trim();

            if input.is_empty() {
                continue;
            }

            match input {
                "exit" | "quit" | ".exit" | ":q" => {
                    println!("\n  {} {}\n",
                        "👋".yellow(),
                        "Goodbye!".truecolor(255, 140, 66).bold()
                    );
                    break;
                }
                "help" | ".help" | ":h" => ui::print_help(),
                "status" | ".status" => self.print_status(),
                "clear" | ".clear" | ":c" => ui::clear_screen(),
                "history" | ".history" => self.print_history(),
                "reset" | ".reset" => self.reset_conversation(),
                "config" | ".config" => self.print_config(),
                "tools" | ".tools" => self.list_tools().await,
                _ => self.process_input(input).await?,
            }
        }

        Ok(())
    }

    async fn list_tools(&self) {
        println!();
        println!("  {} {}",
            "🛠️".truecolor(147, 112, 219),
            "Available Tools".truecolor(147, 112, 219).bold()
        );
        println!();

        let tools = self.tool_registry.list().await;
        if tools.is_empty() {
            println!("  {} {}",
                "◦".truecolor(100, 100, 100),
                "No tools available".bright_black()
            );
        } else {
            for tool in tools {
                println!("  {} {}",
                    "▸".truecolor(147, 112, 219),
                    tool.name.bright_cyan().bold()
                );
                println!("      {}", tool.description.bright_white());
                println!();
            }
        }
        println!();
    }

    async fn process_input(&mut self, input: &str) -> anyhow::Result<()> {
        use std::sync::{Arc, Mutex};

        ui::print_user_message(input);

        let client = ApiClient::new(self.state.settings.clone());

        if client.get_api_key().is_none() {
            ui::print_error("API key not configured\n\nSet it with:\n  claude-code config set api_key \"your-api-key\"");
            return Ok(());
        }

        self.conversation_history.push(ChatMessage::user(input));

        // Show typing indicator
        ui::print_typing_indicator();

        // Get available tools
        let tools = self.get_tool_definitions().await;

        // Use ConversationEngine for unified streaming + tool call handling
        let engine = crate::api::ConversationEngine::with_tools(client, self.tool_registry.clone());

        // Wrap mutable state in Arc<Mutex<>> for thread-safe interior mutability
        let streaming_message = Arc::new(Mutex::new(ui::StreamingMessage::new()));
        let last_content_len = Arc::new(Mutex::new(0usize));
        let has_streaming = Arc::new(Mutex::new(false));

        let streaming_message_clone = streaming_message.clone();
        let last_content_len_clone = last_content_len.clone();
        let has_streaming_clone = has_streaming.clone();

        let messages = self.conversation_history.clone();

        let result = engine.execute_streaming(messages, tools, move |event| {
            use crate::api::StreamEvent;
            match event {
                StreamEvent::ContentChunk(content) => {
                    // Typewriter effect - output character by character
                    let mut last_len = last_content_len_clone.lock().unwrap();
                    if content.len() > *last_len {
                        let new_chars = &content[*last_len..];
                        for c in new_chars.chars() {
                            streaming_message_clone.lock().unwrap().add_chunk(&c.to_string());
                        }
                        *last_len = content.len();
                        *has_streaming_clone.lock().unwrap() = true;
                    }
                }
                StreamEvent::ToolCallDetected { name, .. } => {
                    println!();
                    print!("  {}", "●".truecolor(147, 112, 219).bold());
                    println!(" {}", "Claude".truecolor(200, 150, 255).bold());
                    println!();
                    println!("  {} {}", "🛠️".yellow(), "Using tools...".yellow());
                    println!();
                    println!("  {} {} {}",
                        "▸".truecolor(147, 112, 219),
                        "Executing".truecolor(147, 112, 219),
                        name.bright_cyan().bold()
                    );
                }
                StreamEvent::ToolExecutionCompleted { name: _, .. } => {
                    println!("  {} {}", "✓".green(), "Tool execution complete".green());
                }
                StreamEvent::Done { content } => {
                    // Don't call finish() here - will be called outside closure
                    if !*has_streaming_clone.lock().unwrap() {
                        ui::print_claude_message(&content);
                    }
                }
                StreamEvent::Error(err) => {
                    ui::print_error(&err);
                }
                _ => {}
            }
        }).await;

        // Finish streaming message outside the closure
        if *has_streaming.lock().unwrap() {
            let msg = Arc::try_unwrap(streaming_message)
                .unwrap_or_else(|_| panic!("Failed to unwrap Arc"))
                .into_inner()
                .unwrap();
            msg.finish();
        }

        match result {
            Ok((_content, updated_messages)) => {
                self.conversation_history = updated_messages;
            }
            Err(e) => {
                ui::print_error(&format!("Conversation error: {}", e));
            }
        }

        Ok(())
    }

    async fn get_tool_definitions(&self) -> Vec<ToolDefinition> {
        let tools = self.tool_registry.list().await;
        tools
            .into_iter()
            .map(|tool| {
                ToolDefinition::new(
                    &tool.name,
                    &tool.description,
                    tool.input_schema,
                )
            })
            .collect()
    }

    fn print_status(&self) {
        let status = ui::StatusInfo {
            model: self.state.settings.model.clone(),
            api_base: self.state.settings.api.base_url.clone(),
            max_tokens: self.state.settings.api.max_tokens.to_string(),
            timeout: self.state.settings.api.timeout,
            streaming: self.state.settings.api.streaming,
            message_count: self.conversation_history.len(),
            api_key_set: self.state.settings.api.get_api_key(&self.state.settings.model).is_some(),
        };
        ui::print_status(&status);
    }

    fn print_history(&self) {
        println!();
        if self.conversation_history.is_empty() {
            println!("  {} {}",
                "◦".truecolor(100, 100, 100),
                "No conversation history".bright_black()
            );
        } else {
            println!("  {} {}",
                "◦".truecolor(147, 112, 219),
                format!("Conversation history ({} messages)", self.conversation_history.len())
                    .truecolor(147, 112, 219).bold()
            );
            println!();

            for (i, msg) in self.conversation_history.iter().enumerate() {
                let role_label = match msg.role.as_str() {
                    "user" => "You".truecolor(255, 180, 100),
                    "assistant" => "Claude".truecolor(200, 150, 255),
                    "tool" => "Tool".truecolor(100, 200, 100),
                    _ => "Unknown".bright_black(),
                };

                let content = msg.content.as_deref().unwrap_or("");
                let preview: String = if content.is_empty() {
                    if let Some(tool_calls) = &msg.tool_calls {
                        format!("[{} tool call(s)]", tool_calls.len())
                    } else {
                        "[empty]".to_string()
                    }
                } else {
                    content.chars().take(50).collect()
                };
                let suffix = if content.len() > 50 { "..." } else { "" };

                println!("  {}. {}  {}{}",
                    (i + 1).to_string().truecolor(100, 100, 100),
                    role_label,
                    preview.bright_white(),
                    suffix.bright_black()
                );
            }
        }
        println!();
    }

    fn print_config(&self) {
        println!();
        println!("  {} {}",
            "⚙".truecolor(147, 112, 219),
            "Configuration".truecolor(147, 112, 219).bold()
        );
        println!();

        match serde_json::to_string_pretty(&self.state.settings) {
            Ok(json) => {
                for line in json.lines() {
                    println!("  {}", line.bright_white());
                }
            }
            Err(_) => {
                ui::print_error("Failed to serialize configuration");
            }
        }
        println!();
    }

    fn reset_conversation(&mut self) {
        self.conversation_history.clear();
        ui::print_success("Conversation reset");
        println!();
    }
}
