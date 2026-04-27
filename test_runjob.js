// 测试 MCP run_job — 走模型推理的完整链路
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

function waitResponse(id, timeoutMs = 120000) {
  return new Promise((resolve, reject) => {
    const start = Date.now();
    const check = setInterval(() => {
      if (responses[id]) { clearInterval(check); resolve(responses[id]); }
      else if (Date.now() - start > timeoutMs) { clearInterval(check); reject(new Error('timeout')); }
    }, 100);
  });
}

async function main() {
  console.log('=== MCP run_job 测试 ===\n');

  // 1. Initialize
  const initId = sendRequest('initialize', {
    protocolVersion: '2024-11-05',
    capabilities: {},
    clientInfo: { name: 'test', version: '1.0' }
  });
  const init = await waitResponse(initId);
  console.log('1. Initialize:', init?.result?.serverInfo?.name || 'OK');

  // 2. run_job — 简单任务
  console.log('\n2. run_job (简单任务): "list files in current directory"');
  const jobId1 = sendRequest('tools/call', {
    name: 'run_job',
    arguments: {
      job_id: 'job-test-001',
      prompt: 'Run a command to list all .txt files in the current directory. Just run the command, nothing else.',
      model: 'local-27b'
    }
  });
  const job1 = await waitResponse(jobId1);
  console.log('   Status:', job1?.result?.content?.[0]?.text?.substring(0, 200) || JSON.stringify(job1));

  // 3. run_job — 复杂任务（需要思考+多步tool call）
  console.log('\n3. run_job (复杂任务): "分析文件并生成报告"');
  const jobId2 = sendRequest('tools/call', {
    name: 'run_job',
    arguments: {
      job_id: 'job-test-002',
      prompt: 'Create a file called report.txt with the current date and time, then read it back to confirm.',
      model: 'local-27b',
      max_iterations: 5
    }
  });
  const job2 = await waitResponse(jobId2);
  const text2 = job2?.result?.content?.[0]?.text || '';
  console.log('   Response:', text2.substring(0, 300));

  console.log('\n=== 测试完成 ===');
  setTimeout(() => { p.kill(); process.exit(0); }, 1000);
}

main().catch(e => { console.error(e); p.kill(); process.exit(1); });
