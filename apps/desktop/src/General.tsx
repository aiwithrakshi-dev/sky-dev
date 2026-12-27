import { useEffect, useState } from "react";

import { Access } from "./Access";
import { getAppInfo, openPanel, type AppInfo } from "./ipc";
import { button } from "./ui";
import { VoiceSettings } from "./VoiceSettings";
import { Working } from "./Working";

const OS_NAMES: Record<string, string> = { macos: "macOS", windows: "Windows" };

type State = { status: "loading" } | { status: "ready"; info: AppInfo } | { status: "failed" };

export function General() {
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
    <>
      <h1 className="text-xl font-semibold">General</h1>
      <p className="mt-2 text-sm text-neutral-600 dark:text-neutral-400">
        Sky-Dev keeps running when you close this window. Its icon is next to the clock. Give it a
        task, and it does it for you, or shows you how to do it.
      </p>
      <p className="mt-2 text-sm text-neutral-600 dark:text-neutral-400">
        To begin, open Models and connect your AI provider. Doctor tests whether Sky-Dev works on
        this computer.
      </p>
      <button type="button" className={`${button} mt-4`} onClick={() => void openPanel()}>
        Ask Sky-Dev
      </button>
      <Access />
      <Working />
      <VoiceSettings />
      {state.status === "failed" && (
        <p role="alert" className="mt-6 text-sm text-red-700 dark:text-red-400">
          Sky-Dev could not read its version. Quit Sky-Dev from its icon next to the clock, then
          open it again.
        </p>
      )}
      {state.status === "ready" && (
        <dl className="mt-6 divide-y divide-neutral-200 rounded-lg border border-neutral-200 text-sm dark:divide-neutral-700 dark:border-neutral-700">
          <Row label="Version" value={state.info.version} />
          <Row
            label="System"
            value={`${OS_NAMES[state.info.os] ?? state.info.os} (${state.info.arch})`}
          />
        </dl>
      )}
    </>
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
