import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import { Licences } from "./Licences";

afterEach(cleanup);

test("loads the licences, and shows them where the keyboard can scroll them", async () => {
  const text = "tauri 2.13.1 (MIT)\n  https://tauri.app\n\nPermission is hereby granted";
  let finish = () => undefined;
  const load = () =>
    new Promise<string>((done) => {
      finish = () => {
        done(text);
      };
    });
  render(<Licences onBack={vi.fn()} load={load} />);
  // Whoever does not see the page hears where they are.
  const heading = screen.getByRole("heading", { level: 1, name: "Open-source licences" });
  expect(document.activeElement).toBe(heading);
  expect(screen.getByText("Loading…")).toBeTruthy();

  finish();
  const licences = await screen.findByRole("region", { name: "Open-source licences" });
  expect(licences.textContent).toBe(text);
  expect(licences.tabIndex).toBe(0);
  expect(screen.queryByText("Loading…")).toBeNull();
  expect(screen.getByRole("status").textContent).toBe("");
});

test("says what to do when the licences cannot be loaded", async () => {
  const load = () => Promise.reject(new Error("The file is gone"));
  render(<Licences onBack={vi.fn()} load={load} />);
  await vi.waitFor(() => {
    expect(screen.getByRole("status").textContent).toContain("then open it again");
  });
  expect(screen.queryByText("Loading…")).toBeNull();
  expect(screen.queryByRole("region")).toBeNull();
});

test("goes back", () => {
  const onBack = vi.fn();
  render(<Licences onBack={onBack} />);
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(onBack).toHaveBeenCalledOnce();
});
