const http = require('http');

function callLlama(body) {
  return new Promise((resolve, reject) => {
    const req = http.request({
      hostname: '127.0.0.1', port: 9001,
      path: '/v1/chat/completions', method: 'POST',
      headers: { 'Content-Type': 'application/json' }
    }, res => {
      let d = '';
      res.on('data', c => d += c);
      res.on('end', () => resolve(JSON.parse(d)));
    });
    req.on('error', reject);
    req.write(JSON.stringify(body));
    req.end();
  });
}

async function main() {
  // Test: model receives bash tool definition, asked to list files
  console.log('=== 测试模型对 bash 工具的响应 ===\n');

  const r = await callLlama({
    model: 'qwen3.6',
    messages: [
      { role: 'system', content: 'You are a helpful assistant. Use the provided tools to help the user.' },
      { role: 'user', content: 'Run dir /b to list files in current directory' }
    ],
    tools: [
      { type: 'function', function: { name: 'bash', description: 'Execute a shell command', parameters: { type: 'object', properties: { command: { type: 'string', description: 'Command to execute' } }, required: ['command'] } } },
      { type: 'function', function: { name: 'read', description: 'Read file contents', parameters: { type: 'object', properties: { file_path: { type: 'string', description: 'Path to the file to read' } }, required: ['file_path'] } } },
      { type: 'function', function: { name: 'write', description: 'Write content to a file', parameters: { type: 'object', properties: { file_path: { type: 'string', description: 'Path to the file to write' }, content: { type: 'string', description: 'Content to write' } }, required: ['file_path', 'content'] } } }
    ],
    max_tokens: 512,
  });

  const msg = r.choices[0].message;
  console.log('finish_reason:', r.choices[0].finish_reason);
  console.log('content:', JSON.stringify(msg.content));
  console.log('reasoning_content:', JSON.stringify(msg.reasoning_content?.substring(0, 500)));
  console.log('tool_calls:', JSON.stringify(msg.tool_calls, null, 2));
  console.log('usage:', r.usage);
}

main();
