import { Lock } from "lucide-react";

import { openKeyPage, pasteKey, removeKey, testConnection, type ModelsStatus } from "./ipc";
import { Chip } from "./kit";
import { button, field, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

export type Provider = ModelsStatus["providers"][number];

export interface KeyProps {
  provider: Provider;
  /** Asks the core again what is there. */
  refresh: () => Promise<unknown>;
}

/** Whether there is a key of a provider, and everything that can be done about it. */
export function Key({ provider, about, refresh }: KeyProps & { about?: string }) {
  const { busy, outcome, run } = useAction();
  const { id, name, hasKey, tested } = provider;

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-medium">{name}</h2>
        <Chip hue={hasKey ? "emerald" : "amber"}>
          {hasKey ? (tested ? "Connected" : "Key saved") : "Not connected"}
        </Chip>
      </div>
      {hasKey && (
        <div className={`${field} mt-3 flex items-center gap-2 bg-subtle`}>
          <Lock aria-hidden="true" className="size-3.5 shrink-0 text-faint" />
          <span aria-hidden="true" className="font-mono text-faint">
            ••••••••••••••••
          </span>
          <span className="ml-auto truncate text-xs text-faint">Saved</span>
        </div>
      )}
      {tested && (
        <p className={`mt-2 text-xs ${muted}`}>
          Tested {ago(tested.at)} · {tested.ms.toString()} ms
        </p>
      )}
      {about !== undefined && <p className={`mt-2 text-xs ${muted}`}>{about}</p>}
      {!hasKey && (
        <p className={`mt-2 text-xs ${muted}`}>
          Copy your key, then press Paste key. Sky-Dev checks it, saves it and clears the clipboard.
        </p>
      )}
      <div className="mt-3 flex flex-wrap gap-2">
        {hasKey ? (
          <KeyButtons provider={provider} busy={busy} run={run} refresh={refresh} />
        ) : (
          <>
            <button
              type="button"
              className={quietButton}
              aria-label={`Get a key for ${name}`}
              disabled={busy}
              onClick={() => void run(() => openKeyPage(id))}
            >
              Get a key
            </button>
            <button
              type="button"
              className={button}
              aria-label={`Paste key for ${name}`}
              disabled={busy}
              onClick={() => void run(() => paste(provider, refresh))}
            >
              {busy ? "Checking…" : "Paste key"}
            </button>
          </>
        )}
      </div>
      <OutcomeText outcome={outcome} />
    </>
  );
}

export function KeyButtons({
  provider,
  busy,
  run,
  refresh,
}: KeyProps & Pick<ReturnType<typeof useAction>, "busy" | "run">) {
  return (
    <>
      <button
        type="button"
        className={quietButton}
        aria-label={`Test connection to ${provider.name}`}
        disabled={busy}
        onClick={() =>
          void run(async () => {
            try {
              return await testConnection(provider.id);
            } finally {
              await refresh();
            }
          })
        }
      >
        {busy ? "Testing…" : "Test connection"}
      </button>
      <button
        type="button"
        className={quietButton}
        aria-label={`Remove the ${provider.name} key`}
        disabled={busy}
        onClick={() =>
          void run(async () => {
            await removeKey(provider.id);
            await refresh();
            return "Key removed.";
          })
        }
      >
        Remove
      </button>
    </>
  );
}

const AGO = new Intl.RelativeTimeFormat("en", { numeric: "auto" });

/** "5 minutes ago". The time is in seconds since 1970. */
export function ago(at: number) {
  const seconds = Date.now() / 1000 - at;
  if (seconds < 60) return "just now";
  if (seconds < 3600) return AGO.format(-Math.floor(seconds / 60), "minute");
  if (seconds < 86_400) return AGO.format(-Math.floor(seconds / 3600), "hour");
  return AGO.format(-Math.floor(seconds / 86_400), "day");
}

/** Lets the core take the key from the clipboard. */
export async function paste(provider: Provider, refresh: () => Promise<unknown>) {
  const message = await pasteKey(provider.id);
  await refresh();
  return message;
}
