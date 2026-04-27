# cldrust Worker - MCP Integration Guide

## 启动方式

### 1. MCP stdio server 模式

```bash
# 启动 MCP stdio server（等�?stdin 输入�?
cldrust mcp serve

# 或者使用顶层命�?
cldrust mcp-serve
```

### 2. Worker stdin/stdout 模式

```bash
# �?stdin 读取 JSON job，结果输出到 stdout
echo '{"job_id":"test","prompt":"read file.txt","cwd":"/path/to/work"}' | cldrust worker --stdio
```

---

## 接入 CoPaw

�?CoPaw �?MCP 配置中添加：

```json
{
  "mcpServers": {
    "cldrust-worker": {
      "command": "I:\\cldrust\\target\\debug\\cldrust.exe",
      "args": ["mcp", "serve"],
      "env": {
        "DEEPSEEK_API_KEY": "your-api-key-here",
        "ANTHROPIC_API_KEY": "your-anthropic-key"
      }
    }
  }
}
```

### 可用工具

| 工具�?| 描述 | 参数 |
|--------|------|------|
| `run_job` | 执行完整 AI 任务 | job_id, prompt, cwd, model, timeout_seconds, max_iterations, allowed_tools |
| `bash` | 执行 shell 命令 | command, cwd, timeout |
| `read` | 读取文件 | file_path |
| `write` | 写入文件 | file_path, content |
| `edit` | 编辑文件 | file_path, old_text, new_text |

### run_job 参数说明

```json
{
  "job_id": "unique-job-id",
  "prompt": "Your task description",
  "cwd": "/path/to/working/directory",
  "model": "sonnet",
  "timeout_seconds": 300,
  "max_iterations": 20,
  "allowed_tools": ["bash", "read", "write", "edit"]
}
```

---

## 接入 Claude Code

�?Claude Code �?MCP 配置中添加：

```json
{
  "mcpServers": {
    "cldrust-worker": {
      "command": "I:\\cldrust\\target\\debug\\cldrust.exe",
      "args": ["mcp", "serve"],
      "env": {
        "DEEPSEEK_API_KEY": "${DEEPSEEK_API_KEY}"
      }
    }
  }
}
```

---

## E2E 验证

### 手动测试 MCP stdio server

```bash
# 启动 server
cldrust mcp serve

# 在另一个终端发送请求（需要按 Content-Length 格式�?
# 或者直接交互式输入 JSON（简化测试）
```

### 测试工具调用

**Initialize:**
```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}
```

**Tools List:**
```json
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
```

**Bash:**
```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bash","arguments":{"command":"echo hello"}}}
```

**Write:**
```json
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"write","arguments":{"file_path":"test.txt","content":"Hello World"}}}
```

**Read:**
```json
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read","arguments":{"file_path":"test.txt"}}}
```

**Edit:**
```json
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"edit","arguments":{"file_path":"test.txt","old_text":"Hello","new_text":"Hi"}}}
```

---

## 环境变量

| 变量 | 说明 |
|------|------|
| `DEEPSEEK_API_KEY` | DeepSeek API key（默认使用） |
| `ANTHROPIC_API_KEY` | Anthropic API key |
| `DEEPSEEK_BASE_URL` | 自定�?API endpoint |
| `ANTHROPIC_BASE_URL` | 自定�?Anthropic endpoint |

---

## 本地 27B 模型适配

�?`~/.cldrust/settings.json` 中配置：

```json
{
  "api": {
    "api_key": "your-local-api-key",
    "base_url": "http://localhost:8000",
    "max_tokens": 4096,
    "timeout": 300
  },
  "model": "local-27b"
}
```

或者通过环境变量�?

```bash
export DEEPSEEK_API_KEY="your-key"
export DEEPSEEK_BASE_URL="http://localhost:8000/v1"
```

---

## 已知限制

1. **run_job 需�?API key** - 完整 AI 任务执行需要配置有效的 API key
2. **工具调用独立可用** - bash/read/write/edit 工具可以独立调用，无需 API key
3. **Windows 兼容** - Bash 工具�?Windows 上使�?`cmd.exe /C`

---

## 下一�?

- [ ] 添加更多内建工具（glob, grep, list_files�?
- [ ] 支持 streaming 输出
- [ ] 添加任务持久�?
- [ ] 支持多任务并�?
