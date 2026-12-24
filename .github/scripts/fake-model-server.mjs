// Answers like a local model server, for testing the installed app. Wants the
// key "test-key-CANARY" once `--key` is given.
//
// Plans one task the same way every time. A task that contains "never answer"
// gets no reply at all, so that stopping it can be tested. One that contains
// "take your time" gets slow replies, so that the user can take over. One that
// contains "in one go" gets its first two steps in one reply.
import { createServer } from "node:http";

const PLAN = [
  ["open_app", { name: "Notepad", purpose: "To write the note." }],
  ["type_text", { text: "Lunch on Friday", purpose: "The note you asked for." }],
  ["press_keys", { keys: "shift+delete", purpose: "To remove the line again." }],
  ["done", { summary: "The plan is to write the note in Notepad." }],
];
const MODELS = { object: "list", data: [{ id: "test-model" }, { id: "another-model" }] };

const wantsKey = process.argv.includes("--key");
createServer(async (request, response) => {
  const reply = (status, body) => {
    response.writeHead(status, { "Content-Type": "application/json" });
    response.end(JSON.stringify(body));
  };
  if (wantsKey && request.headers.authorization !== "Bearer test-key-CANARY") {
    reply(401, { error: { message: "wrong key" } });
    return;
  }
  if (request.method !== "POST") {
    reply(200, MODELS);
    return;
  }

  let text = "";
  for await (const chunk of request) text += chunk;
  const body = JSON.parse(text);
  const parts = body.messages.flatMap(({ content }) => (Array.isArray(content) ? content : []));
  const pictures = parts.filter(({ type }) => type === "image_url").length;
  const steps = body.messages.filter(({ role }) => role === "tool").length;
  console.log(
    `Server: ${body.tools ? "plan" : "decide"} for ${body.model}, ${steps} steps so far, ${pictures} pictures, ${text.length} bytes`,
  );
  if (body.tools && text.includes("never answer")) {
    response.on("close", () => console.log("Server: the app hung up"));
    return;
  }

  if (text.toLowerCase().includes("take your time") && steps > 0) {
    await new Promise((done) => setTimeout(done, 3000));
  }

  const together = steps === 0 && text.toLowerCase().includes("in one go");
  const calls = together ? PLAN.slice(0, 2) : [PLAN[Math.min(steps, PLAN.length - 1)]];
  const delta = body.tools
    ? {
        tool_calls: calls.map(([name, input], index) => ({
          index,
          id: `call_${steps + index}`,
          type: "function",
          function: { name, arguments: JSON.stringify(input) },
        })),
      }
    : { content: JSON.stringify({ answer: "allow" }) };
  const events = [
    { choices: [{ index: 0, delta }] },
    { choices: [{ index: 0, delta: {}, finish_reason: body.tools ? "tool_calls" : "stop" }] },
    { choices: [], usage: { prompt_tokens: 1000, completion_tokens: 20 } },
  ];
  response.writeHead(200, { "Content-Type": "text/event-stream" });
  for (const event of events) response.write(`data: ${JSON.stringify(event)}\n\n`);
  response.end("data: [DONE]\n\n");
}).listen(wantsKey ? 11435 : 11434, "127.0.0.1");
