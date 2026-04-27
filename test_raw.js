const { spawn } = require('child_process');
const path = require('path');

const BINARY = path.join(__dirname, 'target', 'release', 'cldrust.exe');
const env = { ...process.env, OPENAI_API_KEY: 'local', OPENAI_BASE_URL: 'http://127.0.0.1:9001' };
const p = spawn(BINARY, ['mcp-serve'], { env, stdio: ['pipe', 'pipe', 'pipe'] });

let rawStdout = '';
p.stderr.on('data', d => process.stderr.write(d));
p.stdout.on('data', d => {
  rawStdout += d.toString();
  // 打印所有收到的原始数据
  process.stdout.write(`[RAW ${rawStdout.length}B] ` + d.toString().substring(0, 300) + '\n');
});

function send(method, params) {
  const id = 1;
  const msg = JSON.stringify({ jsonrpc: '2.0', id, method, params });
  p.stdin.write(`Content-Length: ${Buffer.byteLength(msg)}\r\n\r\n${msg}`);
  return id;
}

async function main() {
  // Init
  send('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 't', version: '1.0' } });
  
  // 等一下让 init 完成
  await new Promise(r => setTimeout(r, 2000));
  
  // 发 run_job
  console.log('Sending run_job...');
  send('tools/call', {
    name: 'run_job',
    arguments: { job_id: 'test1', prompt: 'Run dir /b to list files. Return output.', model: 'local-27b', max_iterations: 3 }
  });

  // 等最多 90 秒
  await new Promise(r => setTimeout(r, 90000));
  console.log('\n=== Raw stdout total:', rawStdout.length, 'bytes ===');
  p.kill();
  process.exit(0);
}

main();
