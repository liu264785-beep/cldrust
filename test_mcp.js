/**
 * E2E Test for cldrust MCP stdio server
 * 
 * Usage: node test_mcp.js
 */

const { spawn } = require('child_process');
const path = require('path');

const BINARY = path.join(__dirname, 'target', 'release', 'cldrust.exe');

function makeMcpMessage(msg) {
    const json = JSON.stringify(msg);
    return `Content-Length: ${json.length}\r\n\r\n${json}`;
}

function parseMcpResponses(data) {
    const results = [];
    let remaining = data;
    
    while (remaining.length > 0) {
        const headerEnd = remaining.indexOf('\r\n\r\n');
        if (headerEnd === -1) break;
        
        const header = remaining.substring(0, headerEnd);
        const match = header.match(/Content-Length:\s*(\d+)/i);
        if (!match) break;
        
        const contentLength = parseInt(match[1]);
        const bodyStart = headerEnd + 4;
        const bodyEnd = bodyStart + contentLength;
        
        if (remaining.length < bodyEnd) break;
        
        const body = remaining.substring(bodyStart, bodyEnd);
        try {
            results.push(JSON.parse(body));
        } catch (e) {
            console.error('Parse error:', e.message, 'Body:', body.substring(0, 200));
        }
        
        remaining = remaining.substring(bodyEnd);
    }
    
    return results;
}

async function testMcp() {
    console.log('=== cldrust MCP stdio server E2E Test ===\n');
    
    const proc = spawn(BINARY, ['mcp', 'serve'], {
        stdio: ['pipe', 'pipe', 'pipe'],
        env: { ...process.env }
    });
    
    let allData = '';
    
    proc.stdout.on('data', (data) => {
        allData += data.toString();
    });
    
    proc.stderr.on('data', (data) => {
        const lines = data.toString().trim().split('\n');
        lines.forEach(l => {
            if (l.includes('[cldrust]')) {
                console.log('[server]', l.replace(/^.*\[cldrust\]\s*/, ''));
            }
        });
    });
    
    // Wait for server start
    await new Promise(r => setTimeout(r, 300));
    
    const tests = [
        {
            name: 'Initialize',
            msg: {
                jsonrpc: '2.0', id: 1,
                method: 'initialize',
                params: {
                    protocolVersion: '2024-11-05',
                    capabilities: {},
                    clientInfo: { name: 'test-client', version: '1.0.0' }
                }
            }
        },
        {
            name: 'Tools List',
            msg: {
                jsonrpc: '2.0', id: 2,
                method: 'tools/list',
                params: {}
            }
        },
        {
            name: 'Bash (echo)',
            msg: {
                jsonrpc: '2.0', id: 3,
                method: 'tools/call',
                params: {
                    name: 'bash',
                    arguments: { command: 'echo hello from cldrust', timeout: 10 }
                }
            }
        },
        {
            name: 'Write file',
            msg: {
                jsonrpc: '2.0', id: 4,
                method: 'tools/call',
                params: {
                    name: 'write',
                    arguments: { file_path: 'test_output.txt', content: 'Hello World\nLine 2\nLine 3' }
                }
            }
        },
        {
            name: 'Read file',
            msg: {
                jsonrpc: '2.0', id: 5,
                method: 'tools/call',
                params: {
                    name: 'read',
                    arguments: { file_path: 'test_output.txt' }
                }
            }
        },
        {
            name: 'Edit file',
            msg: {
                jsonrpc: '2.0', id: 6,
                method: 'tools/call',
                params: {
                    name: 'edit',
                    arguments: { file_path: 'test_output.txt', old_text: 'Hello World', new_text: 'Hello Cldrust' }
                }
            }
        },
        {
            name: 'Read after edit',
            msg: {
                jsonrpc: '2.0', id: 7,
                method: 'tools/call',
                params: {
                    name: 'read',
                    arguments: { file_path: 'test_output.txt' }
                }
            }
        },
    ];
    
    // Send all messages with delays
    for (const test of tests) {
        console.log(`\n>>> ${test.name}`);
        proc.stdin.write(makeMcpMessage(test.msg));
        await new Promise(r => setTimeout(r, 300));
    }
    
    // Wait for final responses
    await new Promise(r => setTimeout(r, 500));
    
    proc.kill();
    
    // Parse all responses
    console.log('\n\n=== Responses ===\n');
    const responses = parseMcpResponses(allData);
    
    for (const resp of responses) {
        const id = resp.id || '?';
        if (resp.error) {
            console.log(`[id=${id}] ERROR: ${resp.error.message}`);
        } else if (resp.result) {
            // Check if it's a tool result
            if (resp.result.content) {
                const text = resp.result.content[0]?.text;
                if (text) {
                    try {
                        const parsed = JSON.parse(text);
                        console.log(`[id=${id}]`, JSON.stringify(parsed, null, 2));
                    } catch {
                        console.log(`[id=${id}]`, text);
                    }
                }
            } else if (resp.result.tools) {
                console.log(`[id=${id}] Tools: ${resp.result.tools.map(t => t.name).join(', ')}`);
            } else if (resp.result.serverInfo) {
                console.log(`[id=${id}] Server: ${resp.result.serverInfo.name} v${resp.result.serverInfo.version}`);
            } else {
                console.log(`[id=${id}]`, JSON.stringify(resp.result));
            }
        }
    }
    
    console.log(`\n=== Results: ${responses.length}/${tests.length} responses received ===`);
    
    // Verify
    let passed = 0;
    let failed = 0;
    
    if (responses.length >= 2) passed++; else failed++;
    console.log(`  Initialize: ${responses[0]?.result?.serverInfo ? '✓' : '✗'}`);
    
    if (responses.length >= 2) {
        const toolsResp = responses[1];
        const toolNames = toolsResp?.result?.tools?.map(t => t.name) || [];
        console.log(`  Tools list: ${toolNames.join(', ')}`);
        if (toolNames.includes('bash') && toolNames.includes('read') && toolNames.includes('write') && toolNames.includes('edit')) {
            passed++;
        } else {
            failed++;
        }
    }
    
    // Check bash result
    for (const r of responses) {
        try {
            if (r.result?.content?.[0]?.text) {
                const parsed = JSON.parse(r.result.content[0].text);
                if (parsed.stdout?.includes('hello from cldrust')) {
                    console.log('  Bash tool: ✓');
                    passed++;
                    break;
                }
            }
        } catch {}
    }
    
    // Check write result
    for (const r of responses) {
        try {
            if (r.result?.content?.[0]?.text) {
                const parsed = JSON.parse(r.result.content[0].text);
                if (parsed.success === true && parsed.path) {
                    console.log(`  Write tool: ✓ (${parsed.path})`);
                    passed++;
                    break;
                }
            }
        } catch {}
    }
    
    // Check read result
    for (const r of responses) {
        try {
            if (r.result?.content?.[0]?.text) {
                const parsed = JSON.parse(r.result.content[0].text);
                if (parsed.content?.includes('Hello')) {
                    console.log('  Read tool: ✓');
                    passed++;
                    break;
                }
            }
        } catch {}
    }
    
    // Check edit result  
    for (const r of responses) {
        try {
            if (r.result?.content?.[0]?.text) {
                const parsed = JSON.parse(r.result.content[0].text);
                if (parsed.content?.includes('Hello Cldrust')) {
                    console.log('  Edit tool (verified): ✓');
                    passed++;
                    break;
                }
            }
        } catch {}
    }
    
    console.log(`\n=== ${passed} passed, ${failed} failed ===`);
    
    if (failed > 0) {
        console.log('\nRaw stdout data:');
        console.log(allData);
    }
    
    process.exit(failed > 0 ? 1 : 0);
}

testMcp().catch(e => {
    console.error('Fatal:', e);
    process.exit(1);
});
