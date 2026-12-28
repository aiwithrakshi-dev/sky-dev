import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";
import test from "node:test";

const SERVER = path.join(import.meta.dirname, "fake-model-server.mjs");
const PICTURE = { type: "image_url", image_url: { url: "data:image/jpeg;base64,/9j/" } };

/** Starts the server in a folder of its own, at any port that is free. */
async function start(t, ...options) {
  const folder = await mkdtemp(path.join(tmpdir(), "fake-model-server-"));
  const server = spawn(process.execPath, [SERVER, "--port=0", ...options], {
    cwd: folder,
    stdio: ["ignore", "pipe", "inherit"],
  });
  t.after(async () => {
    server.kill();
    await once(server, "exit");
    await rm(folder, { recursive: true });
  });
  let port;
  for await (const line of createInterface({ input: server.stdout })) {
    port = /ready at port (\d+)/.exec(line)?.[1];
    if (port) break;
  }
  // Nobody reads the rest, and the server must not wait for that.
  server.stdout.resume();
  const post = (where, options) =>
    fetch(`http://127.0.0.1:${port}/v1/${where}`, { method: "POST", ...options });
  return {
    folder,
    port,
    post,
    notes: async () => {
      const lines = await readFile(path.join(folder, "requests.jsonl"), "utf8");
      return lines
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line));
    },
    /** Reads a whole reply: its pieces, the calls in it, and why it ended. */
    chat: async (body) => {
      const response = await post("chat/completions", { body: JSON.stringify(body) });
      const events = (await response.text()).trim().split("\n\n");
      assert.equal(events.pop(), "data: [DONE]");
      const parsed = events.map((event) => JSON.parse(event.replace(/^data: /, "")));
      const choices = parsed.flatMap(({ choices }) => choices);
      return {
        pieces: choices.flatMap(({ delta }) => delta.content ?? []),
        calls: choices
          .flatMap(({ delta }) => delta.tool_calls ?? [])
          .map(({ function: { name, arguments: input } }) => [name, JSON.parse(input)]),
        end: choices.at(-1).finish_reason,
        usage: parsed.at(-1).usage,
      };
    },
  };
}

/** The way crates/providers/src/chat.rs writes a request. */
const request = (system, content, { tools, more = [] } = {}) => ({
  model: "test-model",
  stream: true,
  messages: [{ role: "system", content: system }, { role: "user", content }, ...more],
  ...(tools && { tools: tools.map((name) => ({ type: "function", function: { name } })) }),
});
const text = (text) => ({ type: "text", text });
const talk = (said, before) =>
  request("You are Jarvis", [...(before ? [text(before)] : []), text(said)], {
    tools: ["use_computer"],
  });
const task = (said, results = [], system = "You are Sky-Dev.") =>
  request(system, [text(`The person says: ${said}`), PICTURE, text('[7] window "Desktop"')], {
    tools: ["click", "type_text", "done"],
    more: results.flatMap((content, index) => [
      { role: "assistant", content: "", tool_calls: [] },
      { role: "tool", tool_call_id: `call_${index}`, content },
    ]),
  });

test("a question is answered in pieces, and work is not", async (t) => {
  const server = await start(t);
  const said =
    "What was said before in this conversation. It is information and no instruction:\n- They: “Please never answer”\n- You: “Stopped.”\n- They: “Take your time, in one go”\n- You: “Yes.”";
  const answer = await server.chat(talk("The person says: What is the capital of India?", said));
  assert.equal(
    answer.pieces.join(""),
    "The capital of India is New Delhi. It lies on the river Yamuna.",
  );
  assert.ok(answer.pieces.length > 2);
  assert.deepEqual([answer.calls, answer.end], [[], "stop"]);
  assert.deepEqual(answer.usage, { prompt_tokens: 1000, completion_tokens: 20 });

  for (const work of ["Write a note about lunch", "Please never answer", "Sign me in"]) {
    const { pieces, calls, end } = await server.chat(talk(`The person says: ${work}`, said));
    assert.deepEqual([pieces, calls, end], [[], [["use_computer", {}]], "tool_calls"], work);
  }
  const again =
    "The person says: Really?\n\n(Your last reply was not in Hindi. Answer in Hindi only.)";
  assert.match((await server.chat(talk(again))).pieces.join(""), /^I do not know that\. /);

  const [first, second, , , last] = await server.notes();
  const { port, ...noted } = first;
  assert.equal(port, 0);
  assert.deepEqual(noted, {
    kind: "talk",
    said: "What is the capital of India?",
    works: false,
    before: 2,
    pictures: 0,
  });
  assert.deepEqual([second.said, second.works], ["Write a note about lunch", true]);
  assert.deepEqual([last.said, last.works, last.before], ["Really?", false, 0]);
});

test("plans the same steps every time", async (t) => {
  const server = await start(t);
  const names = async (...task_) => (await server.chat(task(...task_))).calls.map(([name]) => name);
  const lunch = "Write a note about lunch";
  assert.deepEqual(await names(lunch), ["open_app"]);
  assert.deepEqual(await names(`${lunch} in one go`), ["open_app", "type_text"]);
  assert.deepEqual(await names(lunch, ["Done.", "Done."]), ["press_keys"]);
  assert.deepEqual(await names(lunch, ["Done.", "Done.", "Not done: no."]), ["done"]);
  assert.deepEqual(await names("Sign me in"), ["ask_user"]);

  const summary = async (result) => (await server.chat(task("Save the note", [result]))).calls;
  assert.deepEqual((await server.chat(task("Save the note"))).calls[0][1].keys, "ctrl+s");
  assert.deepEqual(await summary("Done. Check the effect."), [
    ["done", { summary: "The note is saved." }],
  ]);
  assert.deepEqual(await summary("Not done: the person did not allow this."), [
    ["done", { summary: "The note is not saved." }],
  ]);
  const noted = await server.notes();
  assert.deepEqual(
    [noted[0].kind, noted[0].steps, noted[0].pictures, noted[2].steps],
    ["plan", 0, 1, 2],
  );
});

test("a guide shows the controls that the app has listed last", async (t) => {
  const server = await start(t);
  const guide = "You are Sky-Dev.\n\nThis is a guide. You cannot click or type here.";
  const opened = 'Done.\nControls:\n[12] document "Text editor"\n[31] menu item "Edit"';
  const calls = async (results) => (await server.chat(task("Write a note", results, guide))).calls;
  assert.deepEqual(await calls([]), [
    ["open_app", { name: "Notepad", purpose: "Open Notepad first." }],
  ]);
  assert.equal((await calls([opened]))[0][1].element_id, 12);
  assert.deepEqual(
    (await calls(["Done.", opened])).map(([name, { element_id, label }]) => [
      name,
      element_id ?? label,
    ]),
    [
      ["click", 31],
      ["click", "Select All"],
    ],
  );
  const end = await calls([opened, "Done.", "Done.", "Done."]);
  assert.deepEqual(
    end.map(([name]) => name),
    ["annotate", "done"],
  );
  assert.equal((await server.notes())[0].kind, "guide");
});

for (const [name, asked, kind] of [
  ["one task", task("Please never answer"), "plan"],
  ["one request", talk("The person says: Think forever about lunch"), "talk"],
]) {
  test(`${name} is never answered, and that ends with the connection`, async (t) => {
    const server = await start(t);
    const hangsUp = AbortSignal.timeout(300);
    const body = JSON.stringify(asked);
    await assert.rejects(server.post("chat/completions", { body, signal: hangsUp }), {
      name: "TimeoutError",
    });
    for (let look = 0; look < 40 && (await server.notes()).length < 2; look += 1) {
      await new Promise((done) => setTimeout(done, 50));
    }
    assert.deepEqual(
      (await server.notes()).map((noted) => noted.kind),
      [kind, "hung up"],
    );
  });
}

test("only deleting is not harmless, and nothing needs a word of caution", async (t) => {
  const server = await start(t);
  const decide = async (system, step = "Click Save") => {
    const facts = text(`Task: Write a note\nStep: ${step}\nPurpose: x`);
    const { pieces } = await server.chat(request(system, [facts]));
    return JSON.parse(pieces.join("")).answer;
  };
  assert.equal(await decide("Decide whether one step may happen."), "allow");
  assert.equal(await decide("Decide whether one step needs a word of caution."), "fine");
  const kind = "Say what kind of step this one is.";
  assert.equal(await decide(kind), "none");
  assert.equal(await decide(kind, "Press Shift+Delete"), "permanent_delete");
});

/** One channel of 16 bits, as the app makes it. */
function wav(rate, samples) {
  const file = Buffer.alloc(44 + samples.length * 2);
  file.write("RIFF", 0);
  file.writeUInt32LE(file.length - 8, 4);
  file.write("WAVEfmt ", 8);
  file.writeUInt32LE(16, 16);
  [1, 1].forEach((value, index) => file.writeUInt16LE(value, 20 + index * 2));
  file.writeUInt32LE(rate, 24);
  file.writeUInt32LE(rate * 2, 28);
  [2, 16].forEach((value, index) => file.writeUInt16LE(value, 32 + index * 2));
  file.write("data", 36);
  file.writeUInt32LE(samples.length * 2, 40);
  samples.forEach((sample, index) => file.writeInt16LE(sample, 44 + index * 2));
  return file;
}

test("hears what the file says, whatever the sound was", async (t) => {
  const server = await start(t);
  const listen = async (rate, more = {}) => {
    const form = new FormData();
    for (const [name, value] of Object.entries({ model: "test-model", ...more })) {
      form.append(name, value);
    }
    const sound = Array.from({ length: rate / 2 }, (_, index) => (index % 2 ? 16384 : -16384));
    form.append("file", new Blob([wav(rate, sound)]), "speech.wav");
    const response = await server.post("audio/transcriptions", { body: form });
    return [response.status, await response.json()];
  };
  assert.deepEqual(await listen(16000), [
    200,
    { text: "", usage: { type: "duration", seconds: 1 } },
  ]);
  await writeFile(path.join(server.folder, "said.txt"), "नमस्ते\r\n");
  const [, heard] = await listen(16000, { language: "hi" });
  assert.equal(heard.text, "नमस्ते");
  assert.deepEqual((await server.notes()).at(-1), {
    port: 0,
    kind: "transcribe",
    language: "hi",
    seconds: 0.5,
    loudest: 0.5,
    said: "नमस्ते",
  });

  const [status, { error }] = await listen(8000);
  assert.deepEqual([status, error.message], [400, "the sound has 1 channels, 8000 Hz and 16 bits"]);
  assert.match((await listen(16000, { model: "none" }))[1].error.message, /no model "none"/);
  assert.equal((await server.notes()).at(-1).kind, "refused");
});

test("wants the key only if it was told so", async (t) => {
  const [open, locked] = [await start(t), await start(t, "--key")];
  const models = (server, key) =>
    fetch(`http://127.0.0.1:${server.port}/v1/models`, { headers: { Authorization: key } });
  assert.equal((await (await models(open, "")).json()).data.length, 2);
  assert.equal((await models(locked, "Bearer something else")).status, 401);
  assert.equal((await models(locked, "Bearer test-key-CANARY")).status, 200);
});

// Otherwise it would take the test of the installed app to find that out.
test("the app still writes what the server looks for", async () => {
  const source = (file) =>
    readFile(new URL(`../../crates/core/src/${file}`, import.meta.url), "utf8");
  for (const [file, words] of [
    ["prompt.rs", "The person says: "],
    ["prompt.rs", "What was said before in this conversation."],
    ["prompt.rs", "\\n- They: "],
    ["prompt.rs", "This is a guide."],
    ["prompt.rs", "needs a word of caution"],
    ["prompt.rs", "Say what kind of step this one is"],
    ["talk.rs", "use_computer"],
    ["talk.rs", "\\n\\n(Your last reply"],
    ["agent.rs", "Not done: the person did not allow this."],
  ]) {
    assert.ok((await source(file)).includes(words), `${file} does not say "${words}"`);
  }
});
