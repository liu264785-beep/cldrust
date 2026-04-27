@echo off
REM Start llama.cpp OpenAI-compatible server with Qwen3.6-27B
REM CPU version (slower but works immediately)

echo Starting llama.cpp server (CPU mode)...
echo Model: J:\models\Qwen3.6-27B-Q4_K_M.gguf
echo API endpoint: http://127.0.0.1:8000/v1
echo.

I:\CoPaw\python.exe -m llama_cpp.server ^
    --model "J:\models\Qwen3.6-27B-Q4_K_M.gguf" ^
    --host 127.0.0.1 ^
    --port 8000 ^
    --n_gpu_layers 0 ^
    --n_ctx 8192 ^
    --n_batch 512 ^
    --verbose

REM To use with cldrust:
REM set DEEPSEEK_API_KEY=local
REM set DEEPSEEK_BASE_URL=http://127.0.0.1:8000/v1
