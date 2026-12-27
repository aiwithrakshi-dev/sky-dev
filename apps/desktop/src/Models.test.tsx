import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type {
  ModelInfo,
  ModelsStatus,
  ProviderId,
  Role,
  SpeechHere,
  SpeechModel,
  UsageSummary,
} from "./ipc";
import { Models } from "./Models";
import { Usage } from "./Usage";

const model = (id: string, extra: Partial<ModelInfo> = {}): ModelInfo => ({
  id,
  name: id,
  vision: null,
  tools: null,
  audio: null,
  price: null,
  ...extra,
});

const speechModel = (id: string, bytes: number): SpeechModel => ({
  id,
  name: `Whisper ${id}`,
  about: "Something about it.",
  bytes,
  downloaded: false,
  received: null,
  kept: 0,
});

/** A small stand-in for the core. Commands can change the status. */
function core(commands: Record<string, (args: never) => unknown>) {
  const status: ModelsStatus = {
    providers: [
      { id: "anthropic", name: "Anthropic", hasKey: false, tested: null },
      { id: "openAi", name: "OpenAI", hasKey: true, tested: null },
      { id: "openRouter", name: "OpenRouter", hasKey: false, tested: null },
      { id: "elevenLabs", name: "ElevenLabs", hasKey: true, tested: null },
      { id: "compatible", name: "Your server", hasKey: false, tested: null },
    ],
    roles: {},
    serverAddress: null,
    speechHere: { model: null },
  };
  const speech: SpeechHere = {
    problem: null,
    models: [speechModel("tiny", 77_691_713), speechModel("base", 147_951_465)],
    model: null,
  };
  const calls: [string, unknown][] = [];
  const preferences = { language: "english" };
  mockIPC((command, args) => {
    calls.push([command, args]);
    if (command === "preferences") return { ...preferences };
    if (command === "models_status") return structuredClone(status);
    if (command === "speech_here") return structuredClone(speech);
    const run = commands[command];
    if (!run) throw new Error(`${command} is not answered`);
    return run(args as never);
  });
  return { status, speech, calls, preferences };
}

const section = async (name: string) => within(await screen.findByRole("region", { name }));

afterEach(() => {
  cleanup();
  clearMocks();
});

test("pastes a key without the page ever seeing it", async () => {
  const { status, calls } = core({
    paste_key: () => {
      status.providers = status.providers.map((provider) => ({
        ...provider,
        hasKey: true,
        tested: null,
      }));
      return "Connected. 12 models are available.";
    },
  });
  render(<Models onVoice={() => {}} />);
  const card = await section("Anthropic");
  expect(card.getByText("Not connected")).toBeTruthy();
  fireEvent.click(card.getByRole("button", { name: "Paste key for Anthropic" }));

  expect(await card.findByText("Connected. 12 models are available.")).toBeTruthy();
  expect(card.getByText("Key saved")).toBeTruthy();
  expect(calls).toContainEqual(["paste_key", { provider: "anthropic" }]);
  // The only text field on the page is for the address of a server.
  expect(screen.getAllByRole("textbox")).toHaveLength(1);
  expect(document.querySelector("input[type=password]")).toBeNull();
});

test("shows why a key was refused and keeps the old state", async () => {
  core({
    paste_key: () => {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
      throw "Anthropic did not accept this key.";
    },
  });
  render(<Models onVoice={() => {}} />);
  const card = await section("Anthropic");
  fireEvent.click(card.getByRole("button", { name: "Paste key for Anthropic" }));
  expect(await card.findByText("Anthropic did not accept this key.")).toBeTruthy();
  expect(card.getByText("Not connected")).toBeTruthy();
});

test("connects a server on this computer", async () => {
  const { status, calls } = core({
    set_server_address: ({ address }: { address: string }) => {
      status.serverAddress = address;
      return "Connected. 1 model is available.";
    },
  });
  render(<Models onVoice={() => {}} />);
  const card = await section("Your server");
  expect(card.getByRole("button", { name: "Connect" })).toHaveProperty("disabled", true);
  fireEvent.change(card.getByLabelText("Address"), { target: { value: "localhost:11434/v1" } });
  fireEvent.click(card.getByRole("button", { name: "Connect" }));
  expect(await card.findByText("Connected. 1 model is available.")).toBeTruthy();
  expect(calls).toContainEqual(["set_server_address", { address: "localhost:11434/v1" }]);
});

test("chooses and tests a planner, leaving out models that cannot see", async () => {
  const { status, calls } = core({
    list_models: () => [
      model("speech"),
      model("blind", { vision: false, tools: true }),
      model("good", {
        vision: true,
        tools: true,
        price: { input: 0.1, output: 0.5, cachedInput: 0.01, cacheWrite: 0.125 },
      }),
    ],
    set_role: ({ provider, model }: { provider: "openAi"; model: ModelInfo }) => {
      status.roles.planner = { provider, model, tested: false };
      return null;
    },
    check_role: () => {
      if (status.roles.planner) status.roles.planner.tested = true;
      return "It saw the test picture and used a tool, in 1.2 seconds.";
    },
  });
  render(<Models onVoice={() => {}} />);
  const planner = await section("Planner");
  fireEvent.click(planner.getByRole("button", { name: "Choose Planner" }));
  // Only connected providers can be chosen.
  const names = planner.getAllByRole("option").map((option) => option.textContent);
  expect(names).toEqual(["Choose a provider", "OpenAI"]);
  fireEvent.change(planner.getByLabelText("Provider"), { target: { value: "openAi" } });

  const list = await planner.findByLabelText("Model");
  // The one with a known price comes first.
  expect([...list.children].map((option) => option.textContent)).toEqual(["good", "speech"]);
  expect(planner.getByText(/1 are hidden/)).toBeTruthy();
  fireEvent.change(list, { target: { value: "good" } });
  expect(planner.getByText(/\$0.10 in, \$0.50 out per million tokens/)).toBeTruthy();
  fireEvent.click(planner.getByRole("button", { name: "Use this model" }));

  fireEvent.click(await planner.findByRole("button", { name: "Test model for Planner" }));
  expect(await planner.findByText("Tested")).toBeTruthy();
  expect(planner.getByText(/saw the test picture/)).toBeTruthy();
  expect(calls.filter(([command]) => command === "check_role")).toHaveLength(1);
  expect(calls).toContainEqual(["list_models", { provider: "openAi", role: "planner" }]);
});

test("chooses a transcriber from the models for speech", async () => {
  const { status, calls } = core({
    // The core lists only what turns speech into text.
    list_models: ({ role }: { role: Role }) =>
      role === "transcriber" ? [model("whisper-1")] : [model("chat")],
    set_role: (chosen: { role: Role; provider: ProviderId; model: ModelInfo }) => {
      status.roles[chosen.role] = { provider: chosen.provider, model: chosen.model, tested: false };
      return null;
    },
  });
  render(<Models onVoice={() => {}} />);
  const transcriber = await section("Transcriber");
  fireEvent.click(transcriber.getByRole("button", { name: "Choose Transcriber" }));
  fireEvent.change(transcriber.getByLabelText("Provider"), { target: { value: "openAi" } });
  // ElevenLabs hears as well, and has no card here.
  expect(transcriber.getByRole("option", { name: "ElevenLabs" })).toBeTruthy();
  const list = await transcriber.findByLabelText("Model");
  expect([...list.children].map((option) => option.textContent)).toEqual(["whisper-1"]);
  expect(calls).toContainEqual(["list_models", { provider: "openAi", role: "transcriber" }]);

  fireEvent.change(list, { target: { value: "whisper-1" } });
  expect(transcriber.getByText(/bills speech by its length/)).toBeTruthy();
  fireEvent.click(transcriber.getByRole("button", { name: "Use this model" }));
  expect(
    await transcriber.findByRole("button", { name: "Test model for Transcriber" }),
  ).toBeTruthy();
  expect(status.roles.transcriber?.model.id).toBe("whisper-1");
  // Pictures and tools have nothing to do with speech.
  expect(transcriber.queryByText(/Pictures:/)).toBeNull();
});

test("the key of ElevenLabs is under Name & voice", async () => {
  core({});
  const onVoice = vi.fn();
  render(<Models onVoice={onVoice} />);
  await section("Anthropic");
  expect(screen.queryByRole("region", { name: "ElevenLabs" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Open Name & voice" }));
  expect(onVoice).toHaveBeenCalled();
});

test("a key of ElevenLabs alone connects nobody who can plan", async () => {
  const { status } = core({});
  status.providers = status.providers.map((provider) => ({
    ...provider,
    hasKey: provider.id === "elevenLabs",
  }));
  render(<Models onVoice={() => {}} />);
  expect(await section("Transcriber")).toBeTruthy();
  expect(screen.getByText("Connect a provider first.")).toBeTruthy();
});

test("says that the models on this computer do not know Kannada", async () => {
  const { preferences } = core({});
  render(<Models onVoice={() => {}} />);
  await (await section("Speech on this computer")).findByText("148 MB");
  expect(screen.queryByText(/do not know it well enough/)).toBeNull();
  cleanup();
  preferences.language = "kannada";
  render(<Models onVoice={() => {}} />);
  expect(await screen.findByText(/do not know it well enough/)).toBeTruthy();
});

test("says that only the largest model on this computer knows some Hindi", async () => {
  const { preferences, speech } = core({});
  preferences.language = "hindi";
  const warning = /only the largest of these models knows some of it/;
  for (const model of [null, "tiny", "base"]) {
    speech.model = model;
    render(<Models onVoice={() => {}} />);
    expect(await screen.findByText(warning)).toBeTruthy();
    cleanup();
  }
  speech.model = "small";
  render(<Models onVoice={() => {}} />);
  await (await section("Speech on this computer")).findByText("148 MB");
  expect(screen.queryByText(warning)).toBeNull();
});

test("says so when a provider has no models for speech", async () => {
  core({ list_models: () => [] });
  render(<Models onVoice={() => {}} />);
  const transcriber = await section("Transcriber");
  fireEvent.click(transcriber.getByRole("button", { name: "Choose Transcriber" }));
  fireEvent.change(transcriber.getByLabelText("Provider"), { target: { value: "openAi" } });
  expect(await transcriber.findByText(/no models that turn speech into text/)).toBeTruthy();
  expect(transcriber.queryByLabelText("Model")).toBeNull();
});

test("downloads a speech model, shows how far it is, and uses it", async () => {
  let finish = () => {};
  const { status, speech } = core({
    download_speech_model: ({ model }: { model: string }) => {
      const wanted = speech.models.find(({ id }) => id === model);
      if (wanted) wanted.received = 0;
      return new Promise((resolve) => {
        finish = () => {
          if (wanted) Object.assign(wanted, { received: null, downloaded: true });
          speech.model = model;
          status.speechHere.model = model;
          resolve("Whisper base is ready.");
        };
      });
    },
    test_speech_model: () => "It works.",
  });
  status.roles.transcriber = { provider: "openAi", model: model("hears"), tested: true };
  render(<Models onVoice={() => {}} />);
  // It needs no provider, so it is there without one.
  const card = await section("Speech on this computer");
  expect(await card.findByText("148 MB")).toBeTruthy();
  expect((await section("Transcriber")).queryByText(/Not in use/)).toBeNull();
  fireEvent.click(card.getByRole("button", { name: "Download Whisper base" }));

  const bar = await card.findByRole("progressbar", { name: "Download of Whisper base" });
  expect(bar).toHaveProperty("value", 0);
  // Only one at a time, and it can be cancelled.
  expect(card.getByRole("button", { name: "Download Whisper tiny" })).toHaveProperty(
    "disabled",
    true,
  );
  expect(card.getByRole("button", { name: "Cancel the download of Whisper base" })).toHaveProperty(
    "disabled",
    false,
  );
  const base = speech.models[1];
  if (base) base.received = 74_000_000;
  expect(await card.findByText("74 of 148 MB")).toBeTruthy();

  finish();
  expect(await card.findByText("Whisper base is ready.")).toBeTruthy();
  expect(await card.findByText("In use")).toBeTruthy();
  expect(card.queryByRole("progressbar")).toBeNull();
  expect(await (await section("Transcriber")).findByText(/Not in use/)).toBeTruthy();

  fireEvent.click(card.getByRole("button", { name: "Test Whisper base" }));
  expect(await card.findByText("It works.")).toBeTruthy();
});

test("cancels a download, and says why another one did not work", async () => {
  let end = () => {};
  const { speech, calls } = core({
    download_speech_model: ({ model }: { model: string }) => {
      if (model === "tiny") {
        if (speech.models[0]) speech.models[0].kept = 31_000_000;
        // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
        throw "Sky-Dev could not reach huggingface.co.";
      }
      const base = speech.models[1];
      if (base) base.received = 1_000_000;
      return new Promise((resolve) => {
        end = () => {
          if (base) base.received = null;
          resolve("The download was cancelled.");
        };
      });
    },
    cancel_speech_download: () => {
      end();
      return null;
    },
  });
  render(<Models onVoice={() => {}} />);
  const card = await section("Speech on this computer");
  fireEvent.click(await card.findByRole("button", { name: "Download Whisper tiny" }));
  expect(await card.findByText("Sky-Dev could not reach huggingface.co.")).toBeTruthy();
  // What arrived of it can be used later, or deleted.
  expect(await card.findByText("31 MB are already here. Download gets the rest.")).toBeTruthy();
  expect(card.getByRole("button", { name: "Delete Whisper tiny" })).toBeTruthy();
  expect(card.queryByRole("button", { name: "Delete Whisper base" })).toBeNull();

  fireEvent.click(await card.findByRole("button", { name: "Download Whisper base" }));
  fireEvent.click(await card.findByRole("button", { name: "Cancel the download of Whisper base" }));
  expect(await card.findByText("The download was cancelled.")).toBeTruthy();
  expect(calls).toContainEqual(["cancel_speech_download", {}]);
  expect(await card.findByRole("button", { name: "Download Whisper base" })).toBeTruthy();
});

test("goes back to a provider, and deletes a speech model", async () => {
  const { status, speech, calls } = core({
    use_speech_model: ({ model }: { model: string | null }) => {
      speech.model = model;
      status.speechHere.model = model;
      return null;
    },
    remove_speech_model: () => {
      const tiny = speech.models[0];
      if (tiny) tiny.downloaded = false;
      return null;
    },
  });
  const tiny = speech.models[0];
  if (tiny) tiny.downloaded = true;
  speech.model = "tiny";
  render(<Models onVoice={() => {}} />);
  const card = await section("Speech on this computer");
  expect(await card.findByText("In use")).toBeTruthy();
  fireEvent.click(card.getByRole("button", { name: "Stop using Whisper tiny" }));
  const use = await card.findByRole("button", { name: "Use Whisper tiny" });
  await vi.waitFor(() => {
    expect(use).toHaveProperty("disabled", false);
  });
  fireEvent.click(use);
  expect(await card.findByText("In use")).toBeTruthy();
  expect(calls).toContainEqual(["use_speech_model", { model: null }]);
  expect(calls).toContainEqual(["use_speech_model", { model: "tiny" }]);

  await vi.waitFor(() => {
    expect(card.getByRole("button", { name: "Delete Whisper tiny" })).toHaveProperty(
      "disabled",
      false,
    );
  });
  fireEvent.click(card.getByRole("button", { name: "Delete Whisper tiny" }));
  expect(await card.findByText("Whisper tiny is deleted.")).toBeTruthy();
  expect(card.getByRole("button", { name: "Download Whisper tiny" })).toBeTruthy();
});

test("says so when this computer cannot turn speech into text", async () => {
  const { speech } = core({});
  speech.problem = "This computer's processor cannot run speech models.";
  render(<Models onVoice={() => {}} />);
  const card = await section("Speech on this computer");
  expect(await card.findByText("This computer's processor cannot run speech models.")).toBeTruthy();
  expect(card.queryByRole("button")).toBeNull();
});

test("shows usage, and says which costs are missing", async () => {
  const totals = { requests: 3, inputTokens: 12345, outputTokens: 67, unpricedRequests: 1 };
  const usage: UsageSummary = {
    today: { ...totals, nanodollars: 1_234_000 },
    tasks: [
      { task: "Model test", ...totals, nanodollars: 250_000_000 },
      { task: "Local", ...totals, requests: 1, nanodollars: 0 },
    ],
    week: { ...totals, nanodollars: 2_100_000_000 },
    tasksThisWeek: 37,
    byProvider: [{ provider: "Anthropic", tasks: 21, ...totals, nanodollars: 1_480_000_000 }],
    days: [0, 1, 2, 3, 4, 5, 6].map((weekday) => ({ weekday, nanodollars: weekday * 1e8 })),
    pricesFrom: "24 December 2026",
  };
  mockIPC((command) => (command === "export_usage" ? "Sky-Dev usage.csv" : usage));
  render(<Usage />);
  const today = await section("Today");
  expect(today.getByText("$0.0012")).toBeTruthy();
  expect(screen.getByText(/12,345 tokens read/)).toBeTruthy();
  expect(screen.getByText(/leaves out 1 requests/)).toBeTruthy();
  expect((await section("This week")).getByText("$2.10")).toBeTruthy();
  expect((await section("Tasks")).getByText("37")).toBeTruthy();
  expect((await section("This week by provider")).getByText(/21 tasks/)).toBeTruthy();
  expect((await section("Last 7 days")).getByText("Saturday: $0.60")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Export as a table" }));
  expect(await screen.findByText("Saved as Sky-Dev usage.csv")).toBeTruthy();
  expect(screen.getByRole("row", { name: /Model test.*\$0.25/ })).toBeTruthy();
  expect(screen.getByRole("row", { name: /Local.*Not known/ })).toBeTruthy();
});
