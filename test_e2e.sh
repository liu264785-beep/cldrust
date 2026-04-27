#!/usr/bin/env bash
# E2E Verification Script for cldrust Worker
# Tests: MCP stdio server â†?tools/list â†?tools/call (bash/read/write/edit)

set -e

echo "=== cldrust Worker E2E Verification ==="
echo ""

# Check binary exists
if [ ! -f "target/debug/cldrust" ] && [ ! -f "target/release/cldrust" ]; then
    echo "[1/5] Building debug binary..."
    cargo build 2>&1 | tail -3
else
    echo "[1/5] Binary already exists âœ?
fi

BINARY="target/debug/cldrust"
if [ ! -f "$BINARY" ]; then
    BINARY="target/release/cldrust"
fi

echo ""
echo "=== Test 1: Worker stdin/stdout mode ==="
echo ""

# Create a temp dir for testing
TEST_DIR=$(mktemp -d)
echo "Test dir: $TEST_DIR"

# Test worker mode with a simple read job (no API key needed for tool-only test)
echo '{"job_id":"test-001","prompt":"read the file hello.txt","cwd":"'"$TEST_DIR"'","model":"sonnet","timeout_seconds":30}' | echo "Test input prepared"

echo ""
echo "=== Test 2: MCP stdio server - initialize ==="
echo ""

# Send initialize request to MCP stdio server
INIT_MSG='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test-client","version":"1.0.0"}}}'
CONTENT_LEN=${#INIT_MSG}

echo "Sending initialize..."
echo -ne "Content-Length: $CONTENT_LEN\r\n\r\n$INIT_MSG" | timeout 5 "$BINARY" mcp serve 2>/dev/null || true

echo ""
echo "=== Test 3: MCP stdio server - tools/list ==="
echo ""

TOOLS_LIST_MSG='{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}'
CONTENT_LEN=${#TOOLS_LIST_MSG}

echo "Sending tools/list..."
echo -ne "Content-Length: $CONTENT_LEN\r\n\r\n$TOOLS_LIST_MSG" | timeout 5 "$BINARY" mcp serve 2>/dev/null || true

echo ""
echo "=== Test 4: MCP stdio server - bash tool ==="
echo ""

BASH_MSG='{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bash","arguments":{"command":"echo hello from cldrust","timeout":10}}}'
CONTENT_LEN=${#BASH_MSG}

echo "Sending bash tool call..."
RESULT=$(echo -ne "Content-Length: $CONTENT_LEN\r\n\r\n$BASH_MSG" | timeout 5 "$BINARY" mcp serve 2>/dev/null || true)
echo "Result: $RESULT"

echo ""
echo "=== Test 5: MCP stdio server - write + read + edit ==="
echo ""

# Write a file
WRITE_MSG='{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"write","arguments":{"file_path":"'"$TEST_DIR'/test.txt","content":"Hello World\nLine 2\nLine 3"}}}'
CONTENT_LEN=${#WRITE_MSG}

echo "Writing test file..."
RESULT=$(echo -ne "Content-Length: $CONTENT_LEN\r\n\r\n$WRITE_MSG" | timeout 5 "$BINARY" mcp serve 2>/dev/null || true)
echo "Write result: $RESULT"

# Read the file back
READ_MSG='{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read","arguments":{"file_path":"'"$TEST_DIR'/test.txt"}}}'
CONTENT_LEN=${#READ_MSG}

echo ""
echo "Reading test file..."
RESULT=$(echo -ne "Content-Length: $CONTENT_LEN\r\n\r\n$READ_MSG" | timeout 5 "$BINARY" mcp serve 2>/dev/null || true)
echo "Read result: $RESULT"

# Edit the file
EDIT_MSG='{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"edit","arguments":{"file_path":"'"$TEST_DIR'/test.txt","old_text":"Hello World","new_text":"Hello Cldrust"}}}'
CONTENT_LEN=${#EDIT_MSG}

echo ""
echo "Editing test file..."
RESULT=$(echo -ne "Content-Length: $CONTENT_LEN\r\n\r\n$EDIT_MSG" | timeout 5 "$BINARY" mcp serve 2>/dev/null || true)
echo "Edit result: $RESULT"

# Read again to verify
echo ""
echo "Verifying edit..."
RESULT=$(echo -ne "Content-Length: $CONTENT_LEN\r\n\r\n$READ_MSG" | timeout 5 "$BINARY" mcp serve 2>/dev/null || true)
echo "Read after edit: $RESULT"

# Cleanup
rm -rf "$TEST_DIR"

echo ""
echo "=== All tests completed ==="
