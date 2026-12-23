import { useEffect, useState } from "react";

import { getAppInfo, type AppInfo } from "./ipc";

const OS_NAMES: Record<string, string> = { macos: "macOS", windows: "Windows" };

type State = { status: "loading" } | { status: "ready"; info: AppInfo } | { status: "failed" };

export function SettingsWindow() {
  const [state, setState] = useState<State>({ status: "loading" });

  useEffect(() => {
    let current = true;
    getAppInfo().then(
      (info) => {
        if (current) setState({ status: "ready", info });
      },
      () => {
        if (current) setState({ status: "failed" });
      },
    );
    return () => {
      current = false;
    };
  }, []);

  return (
    <main className="mx-auto max-w-xl px-8 py-10">
      <h1 className="text-xl font-semibold">Settings</h1>
      <p className="mt-2 text-sm text-neutral-600 dark:text-neutral-400">
        There is nothing to set up yet. Sky-Dev keeps running in the{" "}
        {state.status === "ready" && state.info.os === "macos" ? "menu bar" : "system tray"} when
        you close this window.
      </p>

      <section aria-labelledby="about" className="mt-8">
        <h2 id="about" className="text-sm font-medium">
          About
        </h2>
        {state.status === "failed" && (
          <p role="alert" className="mt-3 text-sm text-red-700 dark:text-red-400">
            Sky-Dev could not read its version. Quit Sky-Dev from its tray icon, then open it again.
          </p>
        )}
        {state.status === "ready" && (
          <dl className="mt-3 divide-y divide-neutral-200 rounded-lg border border-neutral-200 text-sm dark:divide-neutral-700 dark:border-neutral-700">
            <Row label="Version" value={state.info.version} />
            <Row
              label="System"
              value={`${OS_NAMES[state.info.os] ?? state.info.os} (${state.info.arch})`}
            />
          </dl>
        )}
      </section>
    </main>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between px-4 py-3">
      <dt className="text-neutral-600 dark:text-neutral-400">{label}</dt>
      <dd>{value}</dd>
    </div>
  );
}
