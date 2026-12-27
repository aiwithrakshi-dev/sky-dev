import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type { MenuStatus } from "./ipc";
import { Menu } from "./Menu";

const STATUS: MenuStatus = {
  name: "Jarvis",
  mode: "control",
  allowed: true,
  shortcut: "Ctrl+Space",
  privateApp: "Google Chrome",
  isPrivate: false,
  awake: false,
  running: false,
  paused: false,
  marks: false,
  today: { spent: "$0.42", limit: "$2.00", part: 0.21 },
  update: null,
};

vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    disconnect() {}
  },
);

/** Stands in for the core, which keeps what is chosen. */
function core(status: Partial<MenuStatus> = {}) {
  const calls: [string, unknown][] = [];
  const now = { ...STATUS, ...status };
  mockWindows("menu");
  mockIPC(
    (command, args) => {
      calls.push([command, args]);
      if (command === "menu_status") return { ...now };
      if (command === "set_mode") Object.assign(now, args);
      if (command === "set_private") Object.assign(now, args);
      return null;
    },
    { shouldMockEvents: true },
  );
  return { calls, now };
}

afterEach(async () => {
  cleanup();
  await new Promise((done) => setTimeout(done));
  clearMocks();
});

const item = (name: RegExp | string, role = "menuitem") => screen.getByRole(role, { name });

test("chooses how Sky-Dev works, and what it may see", async () => {
  const { calls } = core();
  render(<Menu />);
  const guide = await screen.findByRole("menuitemradio", { name: /^Guide/ });
  expect(item(/^Control/, "menuitemradio").getAttribute("aria-checked")).toBe("true");
  fireEvent.click(guide);
  await vi.waitFor(() => {
    expect(guide.getAttribute("aria-checked")).toBe("true");
  });
  expect(calls).toContainEqual(["set_mode", { mode: "guide" }]);

  const only = item(/^Private mode/, "menuitemcheckbox");
  fireEvent.click(only);
  await vi.waitFor(() => {
    expect(only.getAttribute("aria-checked")).toBe("true");
  });
  expect(calls).toContainEqual(["set_private", { isPrivate: true }]);
  // Neither of them closes the menu.
  expect(calls.map(([name]) => name)).not.toContain("choose_in_menu");
  expect(screen.getByText("$0.42 of $2.00")).toBeTruthy();
});

test("offers only what makes sense right now", async () => {
  const { calls, now } = core();
  render(<Menu />);
  fireEvent.click(await screen.findByRole("menuitem", { name: "Open Jarvis" }));
  expect(calls).toContainEqual(["choose_in_menu", { item: "open" }]);
  expect(screen.queryByRole("menuitem", { name: "Stop the task" })).toBeNull();

  // It is opened again while a task runs.
  Object.assign(now, { awake: true, running: true, marks: true, update: "1.2.4" });
  await act(() => new Promise((done) => setTimeout(done, 10)));
  await act(() => emit("menu-opened"));
  expect(await screen.findByRole("menuitem", { name: "Close Jarvis" })).toBeTruthy();
  for (const [name, does] of [
    ["Pause the task", "pause"],
    ["Stop the task", "stop"],
    ["Clear marks", "clear"],
    ["Update to 1.2.4…", "update"],
    ["Settings…", "settings"],
    ["Quit Sky-Dev", "quit"],
  ] as const) {
    fireEvent.click(item(name));
    expect(calls.at(-1)).toEqual(["choose_in_menu", { item: does }]);
  }
});

test("the arrow keys go through the menu, and Escape closes it", async () => {
  const { calls } = core();
  render(<Menu />);
  const menu = await screen.findByRole("menu", { name: "Sky-Dev" });
  const press = (key: string) => fireEvent.keyDown(document.activeElement ?? menu, { key });
  menu.focus();
  press("ArrowDown");
  expect(document.activeElement).toBe(item(/^Preview/, "menuitemradio"));
  press("ArrowUp");
  expect(document.activeElement).toBe(item("Quit Sky-Dev"));
  press("ArrowDown");
  press("End");
  expect(document.activeElement).toBe(item("Quit Sky-Dev"));
  press("Escape");
  expect(calls.at(-1)).toEqual(["choose_in_menu", { item: "nothing" }]);
});
