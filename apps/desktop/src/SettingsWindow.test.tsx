import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";

import { SettingsWindow } from "./SettingsWindow";

afterEach(() => {
  cleanup();
  clearMocks();
});

test("shows the version and system reported by the core", async () => {
  const calls: string[] = [];
  mockIPC((command) => {
    calls.push(command);
    return { name: "Sky-Dev", version: "1.2.3", os: "windows", arch: "x86_64" };
  });

  render(<SettingsWindow />);

  expect(await screen.findByText("1.2.3")).toBeTruthy();
  expect(screen.getByText("Windows (x86_64)")).toBeTruthy();
  expect(calls).toEqual(["app_info"]);
});

test("says what to do when the core does not answer", async () => {
  mockIPC(() => {
    throw new Error("no answer");
  });

  render(<SettingsWindow />);

  expect((await screen.findByRole("alert")).textContent).toContain("open it again");
});
