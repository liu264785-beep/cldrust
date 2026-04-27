// 持续压测 + GPU 监控
const http = require('http');
const { execSync } = require('child_process');

const prompts = [
  'Write a Python class implementing a thread-safe LRU cache with TTL expiration, get/set/delete operations, and statistics tracking. Full implementation.',
  'Write a Rust async TCP proxy with connection pooling, health checks, load balancing (round-robin), graceful shutdown, and structured logging.',
  'Write a TypeScript Node.js worker pool implementation with task queue, priority support, timeout handling, and automatic scaling.',
  'Write a complete Python data pipeline: CSV reader -> pandas transform -> SQLAlchemy bulk insert -> error logging -> summary report.',
  'Write a Go concurrent web crawler with depth limit, robots.txt parser, rate limiter per domain, and structured JSON output.',
  'Write a Rust CLI tool that recursively searches files by content using regex, with parallel processing, colored output, and context lines.',
  'Write a Python FastAPI backend for a blog: models, CRUD endpoints, JWT auth, pagination, search, and Alembic migration setup.',
  'Write a TypeScript React hook for infinite scroll with intersection observer, data fetching, error retry, and loading states.',
];

function callLlama(prompt, id) {
  return new Promise((resolve) => {
    const body = JSON.stringify({
      model: 'qwen3.6',
      messages: [{ role: 'user', content: prompt }],
      max_tokens: 1000,
    });
    const req = http.request({
      hostname: '127.0.0.1', port: 9001,
      path: '/v1/chat/completions', method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(body) }
    }, (res) => {
      let data = '';
      res.on('data', c => data += c);
      res.on('end', () => {
        try {
          const j = JSON.parse(data);
          resolve({ id, tokens: j.usage?.completion_tokens || 0, speed: j.timings?.predicted_per_second || 0 });
        } catch(e) { resolve({ id, error: e.message }); }
      });
    });
    req.on('error', e => resolve({ id, error: e.message }));
    req.write(body);
    req.end();
  });
}

function gpuUsage() {
  try {
    const out = execSync('nvidia-smi --query-gpu=utilization.gpu,utilization.memory --format=csv,noheader', { encoding: 'utf8' });
    return out.trim();
  } catch { return '?'; }
}

async function main() {
  console.log('=== 持续压测 (8 并发) ===\n');
  
  // 跑3轮
  for (let round = 1; round <= 3; round++) {
    console.log(`--- Round ${round} ---`);
    const start = Date.now();
    const batch = prompts.map((p, i) => callLlama(p, i));
    const results = await Promise.all(batch);
    const ms = Date.now() - start;
    const totalTokens = results.reduce((s, r) => s + (r.tokens || 0), 0);
    const gpu = gpuUsage();
    console.log(`  耗时: ${ms}ms | tokens: ${totalTokens} | 吞吐: ${(totalTokens/ms*1000).toFixed(1)} t/s | GPU: ${gpu}`);
  }
  
  console.log('\n=== 单个请求对比 ===');
  const s1 = Date.now();
  const r1 = await callLlama(prompts[0], 0);
  const singleMs = Date.now() - s1;
  const gpu = gpuUsage();
  console.log(`  耗时: ${singleMs}ms | tokens: ${r1.tokens} | speed: ${r1.speed.toFixed(1)} t/s | GPU: ${gpu}`);
}

main();
