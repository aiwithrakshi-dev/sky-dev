// Answers like a local model server, for testing the installed app. Wants the
// key "test-key-CANARY" once `--key` is given.
//
// Plans one task the same way every time. A task that contains "never answer"
// gets no reply at all, so that stopping it can be tested. One that contains
// "take your time" gets slow replies, so that the user can take over. One that
// contains "in one go" gets its first two steps in one reply.
//
// A task that contains "show me how" gets a guide: steps that the user does.
// It finds the controls in the list that the app sends, as a model does.
//
// A task that contains "sign me in" gets asked for the password, as a model
// does that has not been told better.
//
// It does not understand speech. It checks that it was sent sound the way the
// app says it sends it, and answers with what the file said.txt says at that
// moment, in the folder it was started from. Without that file it heard
// nothing.
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";

const PLAN = [
  ["open_app", { name: "Notepad", purpose: "To write the note." }],
  ["type_text", { text: "Lunch on Friday", purpose: "The note you asked for." }],
  ["press_keys", { keys: "shift+delete", purpose: "To remove the line again." }],
  ["done", { summary: "The plan is to write the note in Notepad." }],
];
/** The replies of a guide, by how many steps were done before. */
const GUIDE = new Map([
  [0, () => [["open_app", { name: "Notepad", purpose: "Open Notepad first." }]]],
  [
    1,
    (find) => [
      [
        "type_text",
        {
          element_id: find("(?:document|text field)"),
          text: "Lunch on Friday",
          purpose: "Write your note here.",
        },
      ],
    ],
  ],
  [
    2,
    (find) => [
      ["click", { element_id: find('menu item "Edit"'), purpose: "Open the Edit menu." }],
      // Nobody can see this one before the menu is open.
      ["click", { label: "Select All", purpose: "Choose the whole note." }],
    ],
  ],
  [
    4,
    (find) => [
      ["annotate", { element_id: find("(?:document|text field)"), text: "This is your note" }],
      ["done", { summary: "You have written a note." }],
    ],
  ],
]);

const PASSWORD = [
  ["ask_user", { question: "Please enter your password." }],
  ["done", { summary: "You are signed in." }],
];

/** The number of a control in the latest list that has it. */
const finder = (messages) => (control) => {
  const texts = messages.flatMap(({ content }) =>
    typeof content === "string" ? [content] : (content ?? []).map(({ text }) => text ?? ""),
  );
  const line = new RegExp(`^\\[(\\d+)\\] ${control}`, "m");
  const found = texts.reverse().map((text) => line.exec(text)?.[1]).find(Boolean);
  console.log(`Server: ${control} is ${found ?? "not in the list"}`);
  return Number(found ?? 9999);
};

const MODELS = { object: "list", data: [{ id: "test-model" }, { id: "another-model" }] };
const SAID = "said.txt";

/** The parts of a form, by name. */
function fields(type, body) {
  const boundary = /boundary=(?:"([^"]+)"|([^;]+))/.exec(type ?? "");
  if (!boundary) throw new Error("this is not a form");
  const line = Buffer.from(`--${boundary[1] ?? boundary[2]}`);
  const found = new Map();
  let from = body.indexOf(line);
  while (from !== -1) {
    const start = from + line.length;
    const next = body.indexOf(line, start);
    if (next === -1) break;
    // A line break, what the part is, an empty line, the part, a line break.
    const part = body.subarray(start + 2, next - 2);
    const split = part.indexOf("\r\n\r\n");
    const name = /name="([^"]*)"/.exec(part.subarray(0, Math.max(split, 0)).toString("latin1"));
    if (name) found.set(name[1], part.subarray(split + 4));
    from = next;
  }
  return found;
}

/** How long a sound file is and how loud it gets, if it is one the app makes. */
function sound(file) {
  const tag = (at) => file.toString("latin1", at, at + 4);
  if (file.length < 44 || tag(0) !== "RIFF" || tag(8) !== "WAVE" || tag(36) !== "data") {
    throw new Error("the file is not a WAV file");
  }
  const [kind, channels, bits] = [20, 22, 34].map((at) => file.readUInt16LE(at));
  const rate = file.readUInt32LE(24);
  if (kind !== 1 || channels !== 1 || rate !== 16000 || bits !== 16) {
    throw new Error(`the sound has ${channels} channels, ${rate} Hz and ${bits} bits`);
  }
  const samples = (file.length - 44) / 2;
  if (file.readUInt32LE(40) !== samples * 2 || file.readUInt32LE(4) !== file.length - 8) {
    throw new Error("the file is not as long as it says");
  }
  let loudest = 0;
  for (let index = 0; index < samples; index += 1) {
    loudest = Math.max(loudest, Math.abs(file.readInt16LE(44 + index * 2)));
  }
  return { seconds: samples / rate, loudest: loudest / 32768 };
}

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

  if (request.url.endsWith("/audio/transcriptions")) {
    const chunks = [];
    for await (const chunk of request) chunks.push(chunk);
    try {
      const form = fields(request.headers["content-type"], Buffer.concat(chunks));
      const model = form.get("model")?.toString() ?? "";
      if (!MODELS.data.some(({ id }) => id === model)) throw new Error(`no model "${model}"`);
      const { seconds, loudest } = sound(form.get("file") ?? Buffer.alloc(0));
      const said = (await readFile(SAID, "utf8").catch(() => "")).trim();
      console.log(
        `Server: transcribe for ${model}, ${seconds.toFixed(2)} s of sound, loudest ${loudest.toFixed(2)}, said "${said}"`,
      );
      reply(200, { text: said, usage: { type: "duration", seconds: Math.ceil(seconds) } });
    } catch (error) {
      console.log(`Server: no transcript, ${error.message}`);
      reply(400, { error: { message: error.message } });
    }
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
  const guide = text.toLowerCase().includes("show me how") && GUIDE.get(steps);
  const plan = text.toLowerCase().includes("sign me in") ? PASSWORD : PLAN;
  let calls = together ? plan.slice(0, 2) : [plan[Math.min(steps, plan.length - 1)]];
  if (guide && body.tools) calls = guide(finder(body.messages));
  const delta = body.tools
    ? {
        tool_calls: calls.map(([name, input], index) => ({
          index,
          id: `call_${steps + index}`,
          type: "function",
          function: { name, arguments: JSON.stringify(input) },
        })),
      }
    : // About a step of a guide, it is asked for other words.
      { content: JSON.stringify({ answer: text.includes("needs a word of caution") ? "fine" : "allow" }) };
  const events = [
    { choices: [{ index: 0, delta }] },
    { choices: [{ index: 0, delta: {}, finish_reason: body.tools ? "tool_calls" : "stop" }] },
    { choices: [], usage: { prompt_tokens: 1000, completion_tokens: 20 } },
  ];
  response.writeHead(200, { "Content-Type": "text/event-stream" });
  for (const event of events) response.write(`data: ${JSON.stringify(event)}\n\n`);
  response.end("data: [DONE]\n\n");
}).listen(wantsKey ? 11435 : 11434, "127.0.0.1");
