import { openKeyPage, pasteKey, removeKey, testConnection, type ModelsStatus } from "./ipc";
import { Chip } from "./kit";
import { button, muted, quietButton } from "./ui";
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
  const { id, name, hasKey } = provider;

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
          <h2 className="font-medium">{name}</h2>
          <Chip hue={hasKey ? "emerald" : "amber"}>{hasKey ? "Key saved" : "No key"}</Chip>
        </div>
        <div className="flex flex-wrap gap-2">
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
      </div>
      {about !== undefined && <p className={`mt-2 text-xs ${muted}`}>{about}</p>}
      {!hasKey && (
        <p className={`mt-2 text-xs ${muted}`}>
          Copy your key, then press Paste key. Sky-Dev checks it, saves it and clears the clipboard.
        </p>
      )}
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
        onClick={() => void run(() => testConnection(provider.id))}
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

/** Lets the core take the key from the clipboard. */
export async function paste(provider: Provider, refresh: () => Promise<unknown>) {
  const message = await pasteKey(provider.id);
  await refresh();
  return message;
}
