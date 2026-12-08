const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { once } = require("node:events");
const { createInterface } = require("node:readline");
const { setTimeout: delay } = require("node:timers/promises");

async function check(run, pendingSec = 15) {
  const child = spawn(process.execPath, ["/work/mcp/idle-wrap.cjs"], {
    env: { ...process.env, VT_MCP_IDLE_SEC: "1", VT_MCP_PENDING_SEC: String(pendingSec) },
    stdio: ["pipe", "pipe", "pipe"],
  });
  const done = once(child, "close");
  const lines = createInterface({ input: child.stdout });
  const output = lines[Symbol.asyncIterator]();
  let stderr = "";
  child.stderr.setEncoding("utf8").on("data", (s) => { stderr += s; });
  const watchdog = setTimeout(() => child.kill("SIGKILL"), 8500);
  function send(method, id, params) {
    child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method, id, params }) + "\n");
  }
  async function request(method, id) {
    send(method, id);
    const { value } = await output.next();
    assert.ok(value, `missing response id=${id}: ${stderr}`);
    assert.deepEqual(JSON.parse(value), { jsonrpc: "2.0", id, result: {} });
  }
  try {
    await request("initialize", 1);
    await run({ child, send, request });
    assert.deepEqual(await done, [0, null], stderr);
    return stderr;
  } finally {
    clearTimeout(watchdog);
    child.stdin.end();
    if (child.exitCode === null && child.signalCode === null) child.kill("SIGTERM");
  }
}

(async () => {
  const idle = /idle timeout; browser session closed/;
  assert.match(await check(async ({ send, request }) => {
    send("hang", "slow");
    await delay(2200); // Больше idle, но меньше TTL: незавершённый запрос держит сессию.
    await request("ping", 2);
    send("notifications/cancelled", undefined, { requestId: "slow" });
  }), idle);
  console.log("  ✓ pending request holds the session; cancellation allows idle shutdown");

  assert.match(await check(async ({ send }) => { send("hang", 2); }, 3), idle);
  console.log("  ✓ stuck request expires and the session closes");

  assert.doesNotMatch(await check(async ({ child }) => { child.stdin.end(); }), idle);
  console.log("  ✓ client EOF closes the wrapper without an idle diagnostic");
})().catch((error) => { console.error(error); process.exitCode = 1; });
