import { Check } from "lucide-react";
import { useCallback, useEffect, useId, useState } from "react";

import {
  cancelSpeechDownload,
  chooseSpeechModel,
  deleteSpeechModel,
  downloadSpeechModel,
  getPreferences,
  getSpeechHere,
  testSpeechModel,
  type Language,
  type SpeechHere as Status,
  type SpeechModel,
} from "./ipc";
import { Chip } from "./kit";
import { button, card, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

/** How often it looks how far a download is. */
const LOOK_EVERY_MS = 500;
/** The largest model. It gets 38 of 100 words wrong, and the others all of them. */
const KNOWS_SOME_HINDI = "small";

/** Speech recognition on this computer: getting a model for it and using it. */
export function SpeechHere({ onChange }: { onChange: () => Promise<unknown> }) {
  const heading = useId();
  const [status, setStatus] = useState<Status | null>(null);
  const [language, setLanguage] = useState<Language | null>(null);
  // Its button stays busy until the model is there. The others still work.
  const download = useAction();
  const { busy, outcome, run } = useAction();

  const look = useCallback(async () => {
    setStatus(await getSpeechHere());
    return null;
  }, []);
  useEffect(() => {
    void run(async () => {
      setLanguage((await getPreferences()).language);
      return look();
    });
  }, [run, look]);

  const downloading = status?.models.find((model) => model.received !== null);
  const follow = download.busy || downloading !== undefined;
  useEffect(() => {
    if (!follow) return;
    const timer = setInterval(() => {
      // The next look comes in a moment.
      look().catch(() => undefined);
    }, LOOK_EVERY_MS);
    return () => {
      clearInterval(timer);
    };
  }, [follow, look]);

  /** Does something, then shows what it changed. */
  const change = async (work: () => Promise<string | null>) => {
    try {
      return await work();
    } finally {
      await look();
      await onChange();
    }
  };

  return (
    <section aria-labelledby={heading} className={card}>
      <h3 id={heading} className="text-sm font-medium">
        Speech on this computer
      </h3>
      <p className={`mt-0.5 text-xs ${muted}`}>
        Turns what you say into text without sending it anywhere, and costs nothing. You download a
        model once, from huggingface.co. After that it also works without internet.
      </p>
      {status?.problem != null && <p className="mt-3 text-sm">{status.problem}</p>}
      {status?.problem === null && (
        <ul className="mt-3 divide-y divide-line">
          {status.models.map((model) => (
            <Row
              key={model.id}
              model={model}
              used={model.id === status.model}
              busy={busy}
              waiting={follow}
              onDownload={() =>
                void download.run(() => change(() => downloadSpeechModel(model.id)))
              }
              onCancel={() => void run(cancelSpeechDownload)}
              onUse={() => void run(() => change(() => chooseSpeechModel(model.id)))}
              onStopUsing={() => void run(() => change(() => chooseSpeechModel(null)))}
              onTest={() => void run(testSpeechModel)}
              onDelete={() =>
                void run(() =>
                  change(async () => {
                    await deleteSpeechModel(model.id);
                    return `${model.name} is deleted.`;
                  }),
                )
              }
            />
          ))}
        </ul>
      )}
      {status?.problem === null && language === "kannada" && (
        <p className="mt-3 text-sm">
          You talk to Sky-Dev in Kannada, and these models do not know it well enough. Use
          ElevenLabs under Name & voice, or a Transcriber below.
        </p>
      )}
      {status?.problem === null && language === "hindi" && status.model !== KNOWS_SOME_HINDI && (
        <p className="mt-3 text-sm">
          You talk to Sky-Dev in Hindi, and only the largest of these models knows some of it. With
          the other two, nearly every word is wrong. Use the largest one, ElevenLabs under Name &
          voice, or a Transcriber below.
        </p>
      )}
      <OutcomeText outcome={download.outcome} />
      <OutcomeText outcome={outcome} />
    </section>
  );
}

interface RowProps {
  model: SpeechModel;
  /** It is the one that turns speech into text. */
  used: boolean;
  busy: boolean;
  /** Something is being downloaded, and only one thing can be. */
  waiting: boolean;
  onDownload: () => void;
  onCancel: () => void;
  onUse: () => void;
  onStopUsing: () => void;
  onTest: () => void;
  onDelete: () => void;
}

function Row({ model, used, busy, waiting, ...on }: RowProps) {
  const { name, about, bytes, downloaded, received, kept } = model;
  const partly = !downloaded && received === null && kept > 0;
  return (
    <li className="py-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0 flex-1 text-sm">
          <p className="font-medium">
            {name}
            <span className={`ml-2 font-normal ${muted}`}>{megabytes(bytes)} MB</span>
            {used && (
              <span className="ml-2">
                <Chip hue="emerald" icon={Check}>
                  In use
                </Chip>
              </span>
            )}
          </p>
          <p className={muted}>{about}</p>
          {partly && (
            <p className={muted}>{megabytes(kept)} MB are already here. Download gets the rest.</p>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          {received !== null ? (
            <button
              type="button"
              className={quietButton}
              aria-label={`Cancel the download of ${name}`}
              onClick={on.onCancel}
            >
              Cancel
            </button>
          ) : downloaded ? (
            <>
              {used && (
                <button
                  type="button"
                  className={quietButton}
                  aria-label={busy ? undefined : `Test ${name}`}
                  disabled={busy}
                  onClick={on.onTest}
                >
                  {busy ? "Working…" : "Test"}
                </button>
              )}
              <button
                type="button"
                className={used ? quietButton : button}
                aria-label={used ? `Stop using ${name}` : `Use ${name}`}
                disabled={busy}
                onClick={used ? on.onStopUsing : on.onUse}
              >
                {used ? "Stop using" : "Use"}
              </button>
            </>
          ) : (
            <button
              type="button"
              className={button}
              aria-label={`Download ${name}`}
              disabled={waiting}
              onClick={on.onDownload}
            >
              Download
            </button>
          )}
          {(downloaded || partly) && (
            <button
              type="button"
              className={quietButton}
              aria-label={`Delete ${name}`}
              disabled={busy || (partly && waiting)}
              onClick={on.onDelete}
            >
              Delete
            </button>
          )}
        </div>
      </div>
      {received !== null && (
        <div className="mt-2 flex items-center gap-3 text-sm">
          <progress
            className="h-2 min-w-0 flex-1 appearance-none overflow-hidden rounded-full [&::-webkit-progress-bar]:bg-hover [&::-webkit-progress-value]:bg-violet-solid "
            aria-label={`Download of ${name}`}
            max={bytes}
            value={received}
          />
          <p className={`tabular-nums ${muted}`}>
            {megabytes(received)} of {megabytes(bytes)} MB
          </p>
        </div>
      )}
    </li>
  );
}

const megabytes = (bytes: number) => Math.round(bytes / 1_000_000).toLocaleString("en-US");
