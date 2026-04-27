@echo off
:: Test cldrust worker with local Qwen3.6-27B model via llama.cpp CUDA server
:: Make sure llama-server is running first: start_llama_server_cuda.bat

set OPENAI_API_KEY=local
set OPENAI_BASE_URL=http://127.0.0.1:9001

echo {"job_id":"test-001","prompt":"say hi in one word","model":"local-27b"} > I:\cldrust\test_input.json
type I:\cldrust\test_input.json | I:\cldrust\target\release\cldrust.exe worker --stdio
echo.
del I:\cldrust\test_input.json
