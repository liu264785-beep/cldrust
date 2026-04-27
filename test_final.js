const { spawn } = require('child_process');
const path = require('path');

const BINARY = path.join(__dirname, 'target', 'release', 'cldrust.exe');
const env = { ...process.env, OPENAI_API_KEY: 'local', OPENAI_BASE_URL: 'http://127.0.0.1:9001' };
const p = spawn(BINARY, ['mcp-serve'], { env, stdio: ['pipe', 'pipe', 'pipe'] });

let buffer = '', responses = {};
let nextId = 1;
p.stderr.on('data', d => process.stderr.write(d));

function send(method, params) {
  const id = nextId++;
  const msg = JSON.stringify({ jsonrpc: '2.0', id, method, params });
  p.stdin.write(`Content-Length: ${Buffer.byteLength(msg)}\r\n\r\n${msg}`);
  return id;
}

p.stdout.on('data', data => {
  buffer += data.toString();
  // 用更健壮的解析
  while (true) {
    // 找 JSON 开始位置
    const jsonStart = buffer.indexOf('{"jsonrpc"');
    if (jsonStart === -1) break;
    
    // 找 Content-Length
    const clMatch = buffer.substring(0, jsonStart).match(/Content-Length:\s*(\d+)/);
    if (!clMatch) break;
    
    const len = parseInt(clMatch[1]);
    // 从 { 开始读 len 个字节
    if (buffer.length < jsonStart + len) break;
    
    const body = buffer.substring(jsonStart, jsonStart + len);
    buffer = buffer.substring(jsonStart + len);
    
    try {
      const j = JSON.parse(body);
      if (j.id !== null && j.id !== undefined) {
        responses[j.id] = j;
      }
    } catch(e) {
      console.log('parse err:', e.message, body.substring(0, 100));
    }
  }
});

function wait(id, ms = 60000) {
  return new Promise((resolve, reject) => {
    const start = Date.now();
    const t = setInterval(() => {
      if (responses[id]) { clearInterval(t); resolve(responses[id]); }
      else if (Date.now() - start > ms) { clearInterval(t); reject(new Error('timeout')); }
    }, 200);
  });
}

async function main() {
  console.log('=== MCP run_job 最终测试 (reasoning ON) ===\n');

  const iid = send('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'test', version: '1.0' } });
  await wait(iid);
  console.log('✅ Init OK\n');

  const tasks = [
    { name: 'bash: 列出文件', prompt: 'Run dir /b to list files. Return output.', max_iter: 3, timeout: 30000 },
    { name: 'write: 创建文件', prompt: 'Write "Hello cldrust!" to cldrust_test.txt', max_iter: 5, timeout: 60000 },
    { name: 'read: 读取文件', prompt: 'Read the file cldrust_test.txt', max_iter: 3, timeout: 30000 },
    { name: '多步: 创建+读取', prompt: 'Step 1: Write "Multi test 123" to multi_test.txt. Step 2: Read it back. Report result.', max_iter: 10, timeout: 90000 },
  ];

  for (const task of tasks) {
    console.log(`📋 ${task.name}`);
    const start = Date.now();
    const id = send('tools/call', {
      name: 'run_job',
      arguments: { job_id: `j${Date.now()}`, prompt: task.prompt, model: 'local-27b', max_iterations: task.max_iter }
    });
    try {
      const res = await wait(id, task.timeout);
      const text = res.result?.content?.[0]?.text || '';
      let parsed;
      try { parsed = JSON.parse(text); } catch { parsed = null; }
      const took = Date.now() - start;
      if (parsed?.status === 'success') {
        console.log(`   ✅ ${took}ms — ${(parsed.final_text || '').substring(0, 120)}`);
      } else if (parsed?.error) {
        console.log(`   ❌ ${took}ms — ${parsed.error}`);
      } else {
        console.log(`   ⚠️ ${took}ms — ${text.substring(0, 150)}`);
      }
    } catch(e) {
      console.log(`   ❌ ${Date.now()-start}ms — ${e.message}`);
    }
  }

  setTimeout(() => { p.kill(); process.exit(0); }, 500);
}

main();
