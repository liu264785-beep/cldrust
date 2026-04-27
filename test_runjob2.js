const { spawn } = require('child_process');
const path = require('path');

const BINARY = path.join(__dirname, 'target', 'release', 'cldrust.exe');
const env = { ...process.env, OPENAI_API_KEY: 'local', OPENAI_BASE_URL: 'http://127.0.0.1:9001' };

const p = spawn(BINARY, ['mcp-serve'], { env, stdio: ['pipe', 'pipe', 'pipe'] });

let buffer = '';
let responses = {};
let requestId = 0;

p.stderr.on('data', d => process.stderr.write(d));

function sendRequest(method, params) {
  const id = ++requestId;
  const msg = JSON.stringify({ jsonrpc: '2.0', id, method, params });
  const frame = `Content-Length: ${Buffer.byteLength(msg)}\r\n\r\n${msg}`;
  p.stdin.write(frame);
  return id;
}

p.stdout.on('data', (data) => {
  buffer += data.toString();
  while (true) {
    const headerEnd = buffer.indexOf('\r\n\r\n');
    if (headerEnd === -1) break;
    const header = buffer.substring(0, headerEnd);
    const match = header.match(/Content-Length: (\d+)/);
    if (!match) break;
    const len = parseInt(match[1]);
    const bodyStart = headerEnd + 4;
    if (buffer.length < bodyStart + len) break;
    const body = buffer.substring(bodyStart, bodyStart + len);
    buffer = buffer.substring(bodyStart + len);
    try {
      const j = JSON.parse(body);
      responses[j.id] = j;
    } catch(e) {}
  }
});

function waitResponse(id, timeoutMs = 180000) {
  return new Promise((resolve, reject) => {
    const start = Date.now();
    const check = setInterval(() => {
      if (responses[id]) { clearInterval(check); resolve(responses[id]); }
      else if (Date.now() - start > timeoutMs) { clearInterval(check); reject(new Error('timeout')); }
    }, 100);
  });
}

async function main() {
  console.log('=== MCP run_job 完整测试 ===\n');

  // Init
  const initId = sendRequest('initialize', {
    protocolVersion: '2024-11-05', capabilities: {},
    clientInfo: { name: 'test', version: '1.0' }
  });
  await waitResponse(initId);
  console.log('✅ Init OK\n');

  const tasks = [
    { name: 'bash: 列出文件', prompt: 'Run dir /b to list files in current directory. Return the output directly.', max_iter: 3 },
    { name: 'write: 创建文件', prompt: 'Write "Hello from cldrust!" to a file called cldrust_test.txt using the write tool.', max_iter: 5 },
    { name: 'read: 读取文件', prompt: 'Read the file cldrust_test.txt and return its content.', max_iter: 3 },
    { name: 'bash: 系统信息', prompt: 'Run systeminfo | findstr /C:"OS" to get OS info. Return the output.', max_iter: 3 },
    { name: '多步: 创建+读取', prompt: 'Step 1: Write "Test content 123" to multi_test.txt. Step 2: Read multi_test.txt to verify. Report success or failure.', max_iter: 10 },
  ];

  for (const task of tasks) {
    console.log(`📋 ${task.name}`);
    const start = Date.now();
    const id = sendRequest('tools/call', {
      name: 'run_job',
      arguments: {
        job_id: `job-${Date.now()}`,
        prompt: task.prompt,
        model: 'local-27b',
        max_iterations: task.max_iter,
      }
    });

    try {
      const res = await waitResponse(id);
      const text = res?.result?.content?.[0]?.text || '';
      const parsed = JSON.parse(text);
      const took = Date.now() - start;
      
      if (parsed.status === 'success') {
        console.log(`   ✅ ${took}ms — ${parsed.final_text?.substring(0, 150)}`);
      } else {
        console.log(`   ❌ ${took}ms — ${parsed.error || 'unknown error'}`);
      }
    } catch(e) {
      console.log(`   ❌ ${Date.now() - start}ms — ${e.message}`);
    }
    console.log();
  }

  // 清理
  console.log('=== 清理测试文件 ===');
  try { require('fs').unlinkSync(path.join(__dirname, 'cldrust_test.txt')); } catch {}
  try { require('fs').unlinkSync(path.join(__dirname, 'multi_test.txt')); } catch {};

  setTimeout(() => { p.kill(); process.exit(0); }, 1000);
}

main().catch(e => { console.error(e); p.kill(); process.exit(1); });
