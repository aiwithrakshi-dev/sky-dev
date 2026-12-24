import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";

import type { ModelInfo, ModelsStatus, ProviderId, Role, UsageSummary } from "./ipc";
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

/** A small stand-in for the core. Commands can change the status. */
function core(commands: Record<string, (args: never) => unknown>) {
  const status: ModelsStatus = {
    providers: [
      { id: "anthropic", name: "Anthropic", hasKey: false },
      { id: "openAi", name: "OpenAI", hasKey: true },
      { id: "openRouter", name: "OpenRouter", hasKey: false },
      { id: "compatible", name: "Your server", hasKey: false },
    ],
    roles: {},
    serverAddress: null,
  };
  const calls: [string, unknown][] = [];
  mockIPC((command, args) => {
    calls.push([command, args]);
    if (command === "models_status") return structuredClone(status);
    const run = commands[command];
    if (!run) throw new Error(`${command} is not answered`);
    return run(args as never);
  });
  return { status, calls };
}

const section = async (name: string) => within(await screen.findByRole("region", { name }));

afterEach(() => {
  cleanup();
  clearMocks();
});

test("pastes a key without the page ever seeing it", async () => {
  const { status, calls } = core({
    paste_key: () => {
      status.providers = status.providers.map((provider) => ({ ...provider, hasKey: true }));
      return "Connected. 12 models are available.";
    },
  });
  render(<Models />);
  const card = await section("Anthropic");
  expect(card.getByText("No key")).toBeTruthy();
  fireEvent.click(card.getByRole("button", { name: "Paste key for Anthropic" }));

  expect(await card.findByText("Connected. 12 models are available.")).toBeTruthy();
  expect(card.getByText("✓ Key saved")).toBeTruthy();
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
  render(<Models />);
  const card = await section("Anthropic");
  fireEvent.click(card.getByRole("button", { name: "Paste key for Anthropic" }));
  expect(await card.findByText("Anthropic did not accept this key.")).toBeTruthy();
  expect(card.getByText("No key")).toBeTruthy();
});

test("connects a server on this computer", async () => {
  const { status, calls } = core({
    set_server_address: ({ address }: { address: string }) => {
      status.serverAddress = address;
      return "Connected. 1 model is available.";
    },
  });
  render(<Models />);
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
  render(<Models />);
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
  expect(await planner.findByText("✓ Tested")).toBeTruthy();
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
  render(<Models />);
  const transcriber = await section("Transcriber");
  fireEvent.click(transcriber.getByRole("button", { name: "Choose Transcriber" }));
  fireEvent.change(transcriber.getByLabelText("Provider"), { target: { value: "openAi" } });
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

test("says so when a provider has no models for speech", async () => {
  core({ list_models: () => [] });
  render(<Models />);
  const transcriber = await section("Transcriber");
  fireEvent.click(transcriber.getByRole("button", { name: "Choose Transcriber" }));
  fireEvent.change(transcriber.getByLabelText("Provider"), { target: { value: "openAi" } });
  expect(await transcriber.findByText(/no models that turn speech into text/)).toBeTruthy();
  expect(transcriber.queryByLabelText("Model")).toBeNull();
});

test("shows usage, and says which costs are missing", async () => {
  const totals = { requests: 3, inputTokens: 12345, outputTokens: 67, unpricedRequests: 1 };
  const usage: UsageSummary = {
    today: { ...totals, nanodollars: 1_234_000 },
    tasks: [
      { task: "Model test", ...totals, nanodollars: 250_000_000 },
      { task: "Local", ...totals, requests: 1, nanodollars: 0 },
    ],
    pricesFrom: "24 December 2026",
  };
  mockIPC(() => usage);
  render(<Usage />);
  const today = await section("Today");
  expect(today.getByText("$0.0012")).toBeTruthy();
  expect(today.getByText(/12,345 tokens read/)).toBeTruthy();
  expect(today.getByText(/leaves out 1 requests/)).toBeTruthy();
  expect(screen.getByRole("row", { name: /Model test.*\$0.25/ })).toBeTruthy();
  expect(screen.getByRole("row", { name: /Local.*Not known/ })).toBeTruthy();
});
