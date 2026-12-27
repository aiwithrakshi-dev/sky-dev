import { KeyRound } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import { getModelsStatus, setServerAddress, type ModelsStatus } from "./ipc";
import { ago, Key, KeyButtons, paste, type KeyProps, type Provider } from "./Key";
import { Chip, Empty, Page } from "./kit";
import { RolePicker } from "./RolePicker";
import { SpeechHere } from "./SpeechHere";
import { button, card, field, link, muted, quietButton, rows } from "./ui";
import { OutcomeText, useAction } from "./useAction";

interface Props {
  /** Opens the page with the voice, and the key that belongs to it. */
  onVoice: () => void;
}

export function Models({ onVoice }: Props) {
  const [status, setStatus] = useState<ModelsStatus | null>(null);
  const { outcome, run } = useAction();

  const refresh = useCallback(async () => {
    setStatus(await getModelsStatus());
    return null;
  }, []);
  useEffect(() => {
    void run(refresh);
  }, [run, refresh]);

  const usable = status?.providers.filter((provider) => isUsable(provider, status)) ?? [];
  // It speaks and hears, but none of its models can plan or decide.
  const thinking = usable.filter(({ id }) => id !== "elevenLabs");
  return (
    <Page
      title="Providers & models"
      about="Sky-Dev uses models from your own accounts, and the provider bills you directly. Keys are kept in your computer’s password store. Your requests go straight to the provider you choose, never to us."
    >
      <OutcomeText outcome={outcome} />
      {status && (
        <>
          {usable.length === 0 && status.speechHere.model === null && (
            <Empty
              hue="indigo"
              icon={KeyRound}
              title="Connect your first model"
              about="Copy a key from Anthropic, OpenAI or OpenRouter, then press Paste key. Or use a model on this computer."
            />
          )}
          <div className="grid gap-4 min-[860px]:grid-cols-2">
            {status.providers.map((provider) =>
              provider.id === "elevenLabs" ? null : provider.id === "compatible" ? (
                <ServerCard
                  key={provider.id}
                  provider={provider}
                  address={status.serverAddress}
                  refresh={refresh}
                />
              ) : (
                <ProviderCard key={provider.id} provider={provider} refresh={refresh} />
              ),
            )}
          </div>
          <p className={`text-xs ${muted}`}>
            The key for ElevenLabs is with its voice.{" "}
            <button type="button" className={link} onClick={onVoice}>
              Open Name & voice
            </button>
          </p>

          <h2 className="pt-3 text-base font-medium">Models by role</h2>
          {thinking.length === 0 ? (
            <p className={muted}>Connect a provider first.</p>
          ) : (
            <div className={`${card} ${rows}`}>
              <RolePicker
                job="planner"
                title="Planner"
                description="Looks at the screen and plans each step. It needs to accept pictures and use tools."
                choice={status.roles.planner}
                providers={thinking}
                refresh={refresh}
              />
              <RolePicker
                job="decider"
                title="Decider"
                description="Answers quick questions, such as whether an action is risky. A small, fast model works well."
                choice={status.roles.decider}
                providers={thinking}
                refresh={refresh}
              />
            </div>
          )}

          <h2 className="pt-3 text-base font-medium">Talking to Sky-Dev</h2>
          <p className={muted}>
            Something has to turn what you say into text: this computer, or a model of a provider.
            Without that, you type.
          </p>
          <div className="space-y-3">
            <SpeechHere onChange={refresh} />
            {usable.length > 0 && (
              <div className={card}>
                <RolePicker
                  job="transcriber"
                  title="Transcriber"
                  description="Sends what you say to a provider, which turns it into text."
                  note={
                    status.speechHere.model !== null && status.roles.transcriber
                      ? "Not in use, because this computer does it. Choose a model here to use it instead."
                      : undefined
                  }
                  choice={status.roles.transcriber}
                  providers={usable}
                  refresh={refresh}
                />
              </div>
            )}
          </div>
        </>
      )}
    </Page>
  );
}

function isUsable(provider: Provider, status: ModelsStatus) {
  return provider.id === "compatible" ? status.serverAddress !== null : provider.hasKey;
}

function ProviderCard({ provider, refresh }: KeyProps) {
  return (
    <section aria-label={provider.name} className={card}>
      <Key provider={provider} refresh={refresh} />
    </section>
  );
}

function ServerCard({ provider, address, refresh }: KeyProps & { address: string | null }) {
  const { busy, outcome, run } = useAction();
  const [typed, setTyped] = useState(address ?? "");

  return (
    <section aria-label={provider.name} className={card}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="font-medium">{provider.name}</h2>
        <Chip hue="sky">{address === null ? "Local" : "Connected"}</Chip>
        {provider.tested && (
          <span className={`text-xs ${muted}`}>
            Tested {ago(provider.tested.at)} · {provider.tested.ms.toString()} ms
          </span>
        )}
      </div>
      <p className={`mt-2 text-xs ${muted}`}>
        For Ollama, LM Studio or any other server that speaks OpenAI’s chat format. With a server on
        this computer, nothing leaves it.
      </p>
      <form
        className="mt-3 flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          void run(async () => {
            const message = await setServerAddress(typed);
            await refresh();
            return message;
          });
        }}
      >
        <label className="min-w-0 flex-1 text-xs font-medium">
          Address
          <input
            className={`${field} mt-1 block w-full font-mono text-[13px] font-normal`}
            placeholder="http://localhost:11434/v1"
            spellCheck={false}
            value={typed}
            onChange={(event) => {
              setTyped(event.target.value);
            }}
          />
        </label>
        <button type="submit" className={button} disabled={busy || !typed.trim()}>
          {busy ? "Checking…" : "Connect"}
        </button>
      </form>
      <div className="mt-3 flex flex-wrap items-center gap-2">
        <p className={`text-sm ${muted}`}>
          {provider.hasKey ? "✓ Key saved" : "Only if your server needs a key:"}
        </p>
        {provider.hasKey ? (
          <KeyButtons provider={provider} busy={busy} run={run} refresh={refresh} />
        ) : (
          <button
            type="button"
            className={quietButton}
            aria-label={`Paste key for ${provider.name}`}
            disabled={busy || address === null}
            onClick={() => void run(() => paste(provider, refresh))}
          >
            Paste key
          </button>
        )}
      </div>
      <OutcomeText outcome={outcome} />
    </section>
  );
}
