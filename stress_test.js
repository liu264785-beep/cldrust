// 并发压测 llama-server，观察 GPU 利用率
const http = require('http');

const prompts = [
  'Write a complete Python web scraper with async aiohttp, retry logic, rate limiting, and CSV export. Include full error handling.',
  'Write a complete Rust HTTP server using axum with CRUD endpoints, SQLite persistence, JWT auth middleware, and proper error types.',
  'Write a complete TypeScript Express API with WebSocket support, Redis session store, file upload with validation, and Swagger docs.',
  'Write a complete Go microservice with gRPC definition, PostgreSQL repository pattern, circuit breaker, health checks, and Dockerfile.',
  'Write a complete Java Spring Boot application with REST controllers, JPA repositories, DTO mapping, pagination, and integration tests.',
];

function callLlama(prompt, id) {
  return new Promise((resolve, reject) => {
    const body = JSON.stringify({
      model: 'qwen3.6',
      messages: [{ role: 'user', content: prompt }],
      max_tokens: 800,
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
          const tokens = j.usage?.completion_tokens || 0;
          const speed = j.timings?.predicted_per_second?.toFixed(1) || '?';
          const ms = j.timings?.predicted_ms?.toFixed(0) || '?';
          resolve({ id, tokens, speed, ms });
        } catch(e) { resolve({ id, error: e.message }); }
      });
    });
    req.on('error', e => resolve({ id, error: e.message }));
    req.write(body);
    req.end();
  });
}

async function main() {
  console.log('=== 并发压测 llama-server ===');
  console.log(`发送 ${prompts.length} 个并发请求...\n`);

  const start = Date.now();
  const results = await Promise.all(prompts.map((p, i) => callLlama(p, i)));
  const totalMs = Date.now() - start;

  console.log('=== 结果 ===');
  let totalTokens = 0;
  for (const r of results) {
    if (r.error) {
      console.log(`  #${r.id}: ERROR ${r.error}`);
    } else {
      totalTokens += parseInt(r.tokens);
      console.log(`  #${r.id}: ${r.tokens} tokens, ${r.speed} t/s, ${r.ms}ms`);
    }
  }
  console.log(`\n总耗时: ${totalMs}ms, 总 tokens: ${totalTokens}, 整体吞吐: ${(totalTokens/totalMs*1000).toFixed(1)} t/s`);
}

main();
