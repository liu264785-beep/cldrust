const { spawn } = require('child_process');
const path = require('path');
const http = require('http');

// 同时测两条路径：worker 和 MCP

// 1. Worker 模式
console.log('=== Worker 模式 ===');
const wEnv = { ...process.env, OPENAI_API_KEY: 'local', OPENAI_BASE_URL: 'http://127.0.0.1:9001' };
const wInput = JSON.stringify({ job_id: 'w1', prompt: 'Run dir /b to list files. Return output.', model: 'local-27b', max_iterations: 3, timeout_seconds: 60 });
const w = spawn(path.join(__dirname, 'target/release/cldrust.exe'), ['worker', '--stdio'], { env: wEnv, stdio: ['pipe', 'pipe', 'pipe'] });
let wOut = '';
w.stdout.on('data', d => wOut += d);
w.stderr.on('data', d => process.stderr.write('[W] ' + d));
const wStart = Date.now();
w.stdin.write(wInput + '\n');
w.stdin.end();

w.on('close', code => {
  console.log(`Worker (${Date.now()-wStart}ms):`, wOut.trim().substring(0, 200));
  console.log();
  testMcp();
});

// 2. MCP 模式
function testMcp() {
  console.log('=== MCP 模式 ===');
  const p = spawn(path.join(__dirname, 'target/release/cldrust.exe'), ['mcp-serve'], { env: wEnv, stdio: ['pipe', 'pipe', 'pipe'] });
  let buffer = '', responses = {};
  p.stderr.on('data', d => process.stderr.write('[M] ' + d));

  function send(method, params) {
    const id = Date.now();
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
      try { const j = JSON.parse(buffer.substring(start, start + len)); if (j.id) responses[j.id] = j; } catch {}
      buffer = buffer.substring(start + len);
    }
  });

  async function run() {
    const iid = send('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 't', version: '1.0' } });
    await new Promise(r => { const t = setInterval(() => { if (responses[iid]) { clearInterval(t); r(); } }, 100); });
    console.log('MCP Init OK');

    const mStart = Date.now();
    const rid = send('tools/call', {
      name: 'run_job',
      arguments: { job_id: 'm1', prompt: 'Run dir /b to list files. Return output.', model: 'local-27b', max_iterations: 3 }
    });

    await new Promise(r => {
      const t = setInterval(() => {
        if (responses[rid]) {
          clearInterval(t);
          const text = responses[rid].result?.content?.[0]?.text || '';
          console.log(`MCP run_job (${Date.now()-mStart}ms):`, text.substring(0, 200));
          r();
        } else if (Date.now() - mStart > 60000) {
          clearInterval(t);
          console.log(`MCP run_job: TIMEOUT 60s`);
          r();
        }
      }, 200);
    });

    setTimeout(() => { p.kill(); process.exit(0); }, 500);
  }

  setTimeout(run, 500);
}
