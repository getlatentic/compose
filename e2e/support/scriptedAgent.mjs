/**
 * An agent that does what a test wrote down. Compose starts it as it starts any
 * agent of the user's own, over the Agent Client Protocol (JSON lines), so a run
 * is a real one but for the model. Its one argument is a folder: `do.json` there
 * is what to do in the next run, and `saw.json` is what that run was given. A
 * held run does it once there is a `go` there.
 */
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as sleep } from "node:timers/promises";

const folder = process.argv[2];
let cwd = "";

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);

async function work(prompt) {
  const { write = {}, remove = [], rename = {}, say = "Done.", isHeld = false } = JSON.parse(readFileSync(join(folder, "do.json"), "utf8"));
  const notes = readdirSync(cwd, { recursive: true }).filter((path) => path.endsWith(".md")).sort();
  const texts = Object.fromEntries(notes.map((path) => [path, readFileSync(join(cwd, path), "utf8")]));
  writeFileSync(join(folder, "saw.json"), JSON.stringify({ cwd, notes: texts, prompt }));
  while (isHeld && !existsSync(join(folder, "go"))) await sleep(50);
  for (const [path, text] of Object.entries(write)) {
    mkdirSync(dirname(join(cwd, path)), { recursive: true });
    writeFileSync(join(cwd, path), text);
  }
  for (const [from, to] of Object.entries(rename)) renameSync(join(cwd, from), join(cwd, to));
  for (const path of remove) rmSync(join(cwd, path));
  return say;
}

createInterface({ input: process.stdin }).on("line", async (line) => {
  const { id, method, params } = JSON.parse(line);
  if (method === "initialize") send({ id, result: { protocolVersion: 1, agentCapabilities: {}, authMethods: [] } });
  if (method === "session/new") {
    cwd = params.cwd;
    send({ id, result: { sessionId: "one" } });
  }
  if (method === "session/prompt") {
    const text = await work(params.prompt.map((part) => part.text ?? "").join("\n"));
    const update = { sessionUpdate: "agent_message_chunk", content: { type: "text", text } };
    send({ method: "session/update", params: { sessionId: "one", update } });
    send({ id, result: { stopReason: "end_turn" } });
  }
});
