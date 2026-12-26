// A small stand-in for a model server, only for looking at the app.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
const PLAN = [
  ["open_app", { name: "Notepad", purpose: "To write the note." }],
  ["type_text", { text: "Lunch on Friday", purpose: "The note you asked for." }],
  ["press_keys", { keys: "alt+f4", purpose: "To close Notepad again." }],
  ["done", { summary: "The note is written." }],
];
createServer(async (request, response) => {
  const reply = (body) => { response.writeHead(200, { "Content-Type": "application/json" }); response.end(JSON.stringify(body)); };
  if (request.method !== "POST") return reply({ object: "list", data: [{ id: "test-model" }] });
  const chunks = []; for await (const chunk of request) chunks.push(chunk);
  if (request.url.endsWith("/audio/transcriptions")) {
    const said = (await readFile("said.txt", "utf8").catch(() => "")).trim();
    console.log(`Server: heard ${chunks.reduce((n, c) => n + c.length, 0)} bytes, said "${said}"`);
    return reply({ text: said, usage: { type: "duration", seconds: 1 } });
  }
  const text = Buffer.concat(chunks).toString("utf8"); const body = JSON.parse(text);
  const tools = (body.tools ?? []).map((tool) => tool.function.name);
  const steps = body.messages.filter(({ role }) => role === "tool").length;
  const pictures = (text.match(/image_url/g) ?? []).length;
  console.log(`Server: ${tools.length ? tools[0] : "decide"}, ${steps} steps, ${pictures} pictures`);
  let deltas;
  const call = (name, input) => [{ tool_calls: [{ index: 0, id: `call_${steps}`, type: "function", function: { name, arguments: JSON.stringify(input) } }] }];
  let finish = "tool_calls";
  if (tools.includes("use_computer")) {
    if (text.includes("capital")) { deltas = ["The capital of India is New ", "Delhi. More than thirty ", "million people live there."].map((content) => ({ content })); finish = "stop"; }
    else deltas = [{ content: "Okay, I write that note. " }, ...call("use_computer", {})];
  } else if (tools.length) deltas = call(...PLAN[Math.min(steps, PLAN.length - 1)]);
  else { deltas = [{ content: JSON.stringify({ answer: "allow" }) }]; finish = "stop"; }
  response.writeHead(200, { "Content-Type": "text/event-stream" });
  for (const delta of deltas) { response.write(`data: ${JSON.stringify({ choices: [{ index: 0, delta }] })}\n\n`); await new Promise((done) => setTimeout(done, 150)); }
  response.write(`data: ${JSON.stringify({ choices: [{ index: 0, delta: {}, finish_reason: finish }] })}\n\n`);
  response.write(`data: ${JSON.stringify({ choices: [], usage: { prompt_tokens: 1000, completion_tokens: 20 } })}\n\n`);
  response.end("data: [DONE]\n\n");
}).listen(11434, "127.0.0.1");
