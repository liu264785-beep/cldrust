const { spawn } = require('child_process');
const path = require('path');

const BINARY = path.join(__dirname, 'target', 'release', 'cldrust.exe');
const env = { ...process.env, OPENAI_API_KEY: 'local', OPENAI_BASE_URL: 'http://127.0.0.1:9001' };
const p = spawn(BINARY, ['mcp-serve'], { env, stdio: ['pipe', 'pipe', 'pipe'] });

let buffer = '', responses = {}, requestId = 0;
p.stderr.on('data', d => process.stderr.write(d));

function send(method, params) {
  const id = ++requestId;
  const msg = JSON.stringify({ jsonrpc: '2.0', id, method, params });
  p.stdin.write(`Content-Length: ${Buffer.byteLength(msg)}\r\n\r\n${msg}`);
  return id;
}

p.stdout.on('data', data => {
  buffer += data.toString();
  while (true) {
    const hEnd = buffer.indexOf('\r\n\r\n');
    if (hEnd === -1) break;
    const m = buffer.substring(0, hEnd).match(/Content-Length: (\d+)/);
    if (!m) break;
    const len = parseInt(m[1]), start = hEnd + 4;
    if (buffer.length < start + len) break;
    try { responses[requestId] = JSON.parse(buffer.substring(start, start + len)); } catch {}
    buffer = buffer.substring(start + len);
  }
});

function wait(id, ms = 120000) {
  return new Promise((resolve, reject) => {
    const t = setInterval(() => {
      // check all ids up to current
      for (let i = 1; i <= requestId; i++) {
        if (responses[i] && responses[i].id === id) { clearInterval(t); resolve(responses[i]); return; }
      }
      if (Date.now() - start > ms) { clearInterval(t); reject(new Error('timeout')); }
    }, 200);
    const start = Date.now();
  });
}

async function main() {
  console.log('=== MCP run_job 测试 (reasoning ON) ===\n');

  const initId = send('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'test', version: '1.0' } });
  await wait(initId);
  console.log('✅ Init OK\n');

  const tasks = [
    { name: 'bash: 列出文件', prompt: 'Run dir /b to list files in current directory. Return the output.', max_iter: 3 },
    { name: 'write: 创建文件', prompt: 'Write "Hello from cldrust!" to a file called cldrust_test.txt', max_iter: 5 },
    { name: 'read: 读取文件', prompt: 'Read the file cldrust_test.txt and return its content', max_iter: 3 },
    { name: '多步: 创建+读取+验证', prompt: 'Step 1: Write "Test 123" to multi_test.txt. Step 2: Read multi_test.txt to verify. Report result.', max_iter: 10 },
  ];

  for (const task of tasks) {
    console.log(`📋 ${task.name}`);
    const start = Date.now();
    const id = send('tools/call', {
      name: 'run_job',
      arguments: { job_id: `job-${Date.now()}`, prompt: task.prompt, model: 'local-27b', max_iterations: task.max_iter }
    });
    try {
      const res = await wait(id);
      const text = res?.result?.content?.[0]?.text || '';
      let parsed;
      try { parsed = JSON.parse(text); } catch { parsed = { status: 'raw', final_text: text }; }
      const took = Date.now() - start;
      if (parsed.status === 'success') {
        console.log(`   ✅ ${took}ms — ${(parsed.final_text || '').substring(0, 150)}`);
      } else {
        console.log(`   ${parsed.status === 'error' ? '❌' : '⚠️'} ${took}ms — ${(parsed.error || parsed.final_text || text).substring(0, 200)}`);
      }
    } catch (e) {
      console.log(`   ❌ ${Date.now() - start}ms — ${e.message}`);
    }
    console.log();
  }

  setTimeout(() => { p.kill(); process.exit(0); }, 1000);
}

main().catch(e => { console.error(e); p.kill(); process.exit(1); });
