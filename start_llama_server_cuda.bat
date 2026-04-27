@echo off
:: Start llama.cpp server (CUDA) for Qwen3.6-27B-Q4_K_M
:: GPU: RTX 3090 Ti 24GB | Port: 9001
::
:: Optimizations:
::   - All layers GPU offload (-ngl -1)
::   - Q8_0 KV cache quantization (省显存)
::   - 4 parallel slots (可同时服务4个请求)
::   - Continuous batching (默认开启，动态批处理)
::   - KV unified (共享KV buffer，提高并发效率)
::   - Reasoning/thinking off (tool worker不需要思考过程)
::   - Larger batch sizes (加速prefill)
::   - No warmup (已验证过)
::   - No webui (省资源)

echo Starting llama-server (CUDA, optimized) on port 9001...
cd /d I:\cldrust\llama-cpp\bin

llama-server.exe ^
  -m "J:\models\Qwen3.6-27B-Q4_K_M.gguf" ^
  --host 127.0.0.1 ^
  --port 9001 ^
  -ngl -1 ^
  -c 32768 ^
  --parallel 4 ^
  --cont-batching ^
  --kv-unified ^
  --cache-type-k q8_0 ^
  --cache-type-v q8_0 ^
  -b 4096 ^
  -ub 1024 ^
  --threads 4 ^
  --reasoning on ^
  --n-predict 1024 ^
  --prio 2 ^
  --alias qwen3.6 ^
  --no-warmup ^
  --no-webui