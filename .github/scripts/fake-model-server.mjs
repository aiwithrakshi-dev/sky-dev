// Answers like a local model server, for testing the installed app. Wants the key
// "test-key-CANARY" once `--key` is given. It is at the port of Ollama, with a key
// at the one after that, or where `--port=` says.
//
// The app asks it for one of four things:
//
// - What to do about something that was said. It may call only one tool,
//   use_computer. What ends with a question mark is a question, and gets a short
//   answer in two sentences, in pieces, the way models write. Everything else is
//   work, so it calls that tool. "Think forever" gets no reply at all.
// - The next steps of a task. They are the same every time. A task that contains
//   "never answer" gets no reply at all, so that stopping it can be tested. One
//   that contains "take your time" gets slow replies, so that the user can take
//   over. One that contains "in one go" gets its first two steps in one reply.
//   "Save the note" is one step, and one that a spoken yes can allow. "Sign me in"
//   gets asked for the password, as a model does that has not been told better. A
//   guide gets steps that the user does. It finds the controls for them in the list
//   that the app sends, as a model does.
// - What to remember of something that has happened. Only if somebody said "remember".
// - Whether a step is harmless. It always is.
// - Speech as text. It does not understand speech. It checks that it was sent sound
//   the way the app says it sends it, and answers with what the file said.txt says
//   at that moment. Without that file it heard nothing. "Slowly …" gets no reply.
//
// It notes every request in requests.jsonl, one in a line, so that a test can tell
// what has left the app. Both files are in the folder it was started from.
import { appendFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { setTimeout as sleep } from "node:timers/promises";

const PLAN = [
  ["open_app", { name: "Notepad", purpose: "To write the note." }],
  ["type_text", { text: "Lunch on Friday", purpose: "The note you asked for." }],
  ["press_keys", { keys: "shift+delete", purpose: "To remove the line again." }],
  ["done", { summary: "The plan is to write the note in Notepad." }],
];
const SAVE = [
  ["press_keys", { keys: "ctrl+s", purpose: "To keep the note." }],
  ["done", { summary: "The note is saved." }],
];
/** Says what came of it, so that nobody takes a no for a yes. */
const NOT_SAVED = ["done", { summary: "The note is not saved." }];
const PASSWORD = [
  ["ask_user", { question: "Please enter your password." }],
  ["done", { summary: "You are signed in." }],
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

/** In pieces that end in the middle of a word and of a sentence. */
const CAPITAL = ["The capital of In", "dia is New Delhi. It ", "lies on the river", " Yamuna."];
const NO_IDEA = ["I do not know ", "that. Ask me some", "thing else."];

const MODELS = { object: "list", data: [{ id: "test-model" }, { id: "another-model" }] };
const SAID = "said.txt";
const NOTES = "requests.jsonl";
/** What stands before the words of the person, and before what was said earlier. Both are in crates/core/src/prompt.rs. */
const SAYS = "The person says: ";
const BEFORE = "What was said before in this conversation.";

const wantsKey = process.argv.includes("--key");
const own = process.argv.find((argument) => argument.startsWith("--port="));
const port = own ? Number(own.slice("--port=".length)) : wantsKey ? 11435 : 11434;

/** Everything that is written in some messages, in its order. */
const textsOf = (messages) =>
  messages.flatMap(({ content }) =>
    typeof content === "string" ? [content] : (content ?? []).map(({ text }) => text ?? ""),
  );

/**
 * What the person wants. What was said before comes along with it, and does not
 * count: "never answer" was about another task.
 */
function wishOf(messages) {
  const said = textsOf(messages).find((text) => text.startsWith(SAYS)) ?? "";
  // It asks once more if the first answer was in another language, and says so.
  return said.slice(SAYS.length).split("\n\n(Your last reply")[0].trim();
}

/** How much of what was said before comes along. */
const talkedBefore = (messages) =>
  textsOf(messages)
    .filter((text) => text.startsWith(BEFORE))
    .join("")
    .split("\n- They: ").length - 1;

/** The number of a control in the latest list that has it. */
const finder = (messages) => (control) => {
  const line = new RegExp(`^\\[(\\d+)\\] ${control}`, "m");
  const found = textsOf(messages)
    .reverse()
    .map((text) => line.exec(text)?.[1])
    .find(Boolean);
  console.log(`Server: ${control} is ${found ?? "not in the list"}`);
  return Number(found ?? 9999);
};

/** The next steps of a task. */
function planFor(messages, wish, isGuide) {
  const results = messages.filter(({ role }) => role === "tool");
  const steps = results.length;
  const guide = isGuide && GUIDE.get(steps);
  if (guide) return guide(finder(messages));
  if (wish.includes("save the note")) {
    const [last] = textsOf(results.slice(-1));
    const was = last?.startsWith("Not done") ? NOT_SAVED : SAVE[Math.min(steps, SAVE.length - 1)];
    return [was];
  }
  const plan = wish.includes("sign me in") ? PASSWORD : PLAN;
  if (steps === 0 && wish.includes("in one go")) return plan.slice(0, 2);
  return [plan[Math.min(steps, plan.length - 1)]];
}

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

/** One line for whoever reads along, and the same for the test. */
function note(line, request) {
  console.log(`Server: ${line}`);
  appendFileSync(NOTES, `${JSON.stringify({ port, ...request })}\n`);
}

async function transcribe(type, body) {
  const form = fields(type, body);
  const model = form.get("model")?.toString() ?? "";
  if (!MODELS.data.some(({ id }) => id === model)) throw new Error(`no model "${model}"`);
  const language = form.get("language")?.toString() ?? null;
  const { seconds, loudest } = sound(form.get("file") ?? Buffer.alloc(0));
  const said = (await readFile(SAID, "utf8").catch(() => "")).trim();
  note(
    `transcribe for ${model}, language ${language ?? "not told"}, ${seconds.toFixed(2)} s of sound, loudest ${loudest.toFixed(2)}, said "${said}"`,
    { kind: "transcribe", language, seconds, loudest, said },
  );
  return { text: said, usage: { type: "duration", seconds: Math.ceil(seconds) } };
}

/** Writes a reply the way models do, one piece after the other. */
async function stream(response, pieces, reason) {
  const send = (event) => response.write(`data: ${JSON.stringify(event)}\n\n`);
  response.writeHead(200, { "Content-Type": "text/event-stream" });
  for (const [index, delta] of pieces.entries()) {
    if (index > 0) await sleep(120);
    send({ choices: [{ index: 0, delta }] });
  }
  send({ choices: [{ index: 0, delta: {}, finish_reason: reason }] });
  send({ choices: [], usage: { prompt_tokens: 1000, completion_tokens: 20 } });
  response.end("data: [DONE]\n\n");
}

/** Calls of tools, numbered on from the ones before. */
const toCalls = (calls, before) => ({
  tool_calls: calls.map(([name, input], index) => ({
    index,
    id: `call_${before + index}`,
    type: "function",
    function: { name, arguments: JSON.stringify(input) },
  })),
});

/** Says nothing until the app does not want to hear it any more. */
function keepWaiting(response, said) {
  response.on("close", () => note("the app hung up", { kind: "hung up", said }));
}

async function chat(response, text) {
  const { messages, model, tools = [] } = JSON.parse(text);
  const parts = messages.flatMap(({ content }) => (Array.isArray(content) ? content : []));
  const pictures = parts.filter(({ type }) => type === "image_url").length;
  const said = wishOf(messages);
  const wish = said.toLowerCase();
  const size = `${pictures} pictures, ${text.length} bytes`;

  if (tools.some((tool) => tool.function.name === "update_memory")) {
    const happened = textsOf(messages).join("\n");
    const fact = /They said “.*remember that (.+?)[.?]?”/i.exec(happened)?.[1];
    note(`learn, ${fact ?? "nothing"}, ${size}`, { kind: "learn", fact: fact ?? null, pictures });
    const add = fact ? [{ kind: "person", text: `They say that ${fact}.` }] : [];
    const calls = [["update_memory", { add, forget: [] }]];
    await stream(response, [toCalls(calls, 0)], "tool_calls");
    return;
  }
  if (tools.some((tool) => tool.function.name === "use_computer")) {
    const before = talkedBefore(messages);
    const works = !wish.endsWith("?");
    note(
      `talk for ${model}, "${said}", which is ${works ? "work" : "a question"}, after ${before} others, ${size}`,
      {
        kind: "talk",
        said,
        works,
        before,
        pictures,
        ...(text.includes("You have learned") && { knows: true }),
      },
    );
    if (wish.includes("think forever")) {
      keepWaiting(response, said);
    } else if (works) {
      await stream(response, [toCalls([["use_computer", {}]], 0)], "tool_calls");
    } else {
      const answer = wish.includes("capital of india") ? CAPITAL : NO_IDEA;
      await stream(
        response,
        answer.map((content) => ({ content })),
        "stop",
      );
    }
    return;
  }

  if (tools.length === 0) {
    note(`decide for ${model}, ${size}`, { kind: "decide", pictures });
    let answer = "allow";
    // About a step of a guide, it is asked for other words.
    if (text.includes("needs a word of caution")) answer = "fine";
    // Which kind of step it is, for somebody who is only asked about the essentials.
    else if (text.includes("Say what kind of step this one is"))
      answer = /^Step: .*delete/im.test(textsOf(messages).join("\n")) ? "permanent_delete" : "none";
    await stream(response, [{ content: JSON.stringify({ answer }) }], "stop");
    return;
  }

  const steps = messages.filter(({ role }) => role === "tool").length;
  // The way of working is chosen in the app, and is not in the words.
  const system = textsOf(messages.filter(({ role }) => role === "system")).join("\n");
  const isGuide = system.includes("This is a guide.");
  const kind = isGuide ? "guide" : "plan";
  note(`${kind} for ${model}, "${said}", ${steps} steps so far, ${size}`, {
    kind,
    said,
    steps,
    pictures,
  });
  if (wish.includes("never answer")) {
    keepWaiting(response, said);
    return;
  }
  if (wish.includes("take your time") && steps > 0) await sleep(3000);
  await stream(response, [toCalls(planFor(messages, wish, isGuide), steps)], "tool_calls");
}

const server = createServer(async (request, response) => {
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

  const chunks = [];
  for await (const chunk of request) chunks.push(chunk);
  const body = Buffer.concat(chunks);
  try {
    if (request.url.endsWith("/audio/transcriptions")) {
      const heard = await transcribe(request.headers["content-type"], body);
      if (heard.text.startsWith("Slowly")) keepWaiting(response, heard.text);
      else reply(200, heard);
    } else {
      await chat(response, body.toString());
    }
  } catch (error) {
    note(`refused, ${error.message}`, { kind: "refused", why: error.message });
    if (response.headersSent) response.end();
    else reply(400, { error: { message: error.message } });
  }
});
server.listen(port, "127.0.0.1", () => {
  console.log(`Server: ready at port ${server.address().port}`);
});
