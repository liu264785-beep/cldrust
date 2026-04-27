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
    const body = buffer.substring(start, start + len);
    buffer = buffer.substring(start + len);
    try {
      const j = JSON.parse(body);
      if (j.id) responses[j.id] = j;
    } catch(e) { console.log('parse err:', e.message, body.substring(0,100)); }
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
  // Init
  const iid = send('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'test', version: '1.0' } });
  await wait(iid);
  console.log('Init OK');

  // Just one bash job
  console.log('\nSending: bash dir /b...');
  const start = Date.now();
  const id = send('tools/call', {
    name: 'run_job',
    arguments: { job_id: 'bash-test', prompt: 'Run dir /b to list files. Return output.', model: 'local-27b', max_iterations: 3 }
  });

  try {
    const res = await wait(id, 90000);
    console.log(`Response (${Date.now()-start}ms):`, JSON.stringify(res.result?.content?.[0] || res, null, 2).substring(0, 500));
  } catch(e) {
    console.log(`${Date.now()-start}ms: ${e.message}`);
  }

  setTimeout(() => { p.kill(); process.exit(0); }, 500);
}

main();
