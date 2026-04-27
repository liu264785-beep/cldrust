@echo off
REM Install llama-cpp-python with CUDA support
REM This will enable GPU acceleration for faster inference

echo Installing llama-cpp-python with CUDA 12 support...
echo.

REM Uninstall CPU version
I:\CoPaw\python.exe -m pip uninstall llama-cpp-python -y

REM Install CUDA version
set CMAKE_ARGS=-DGGML_CUDA=on
set FORCE_CMAKE=1
I:\CoPaw\python.exe -m pip install llama-cpp-python --no-cache-dir --force-reinstall --upgrade --verbose

echo.
echo Installation complete. Test with:
echo I:\CoPaw\python.exe -c "from llama_cpp import Llama; print('OK')"
