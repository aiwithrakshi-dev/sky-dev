import { Check } from "lucide-react";
import { useId, useState } from "react";

import {
  checkRole,
  listModels,
  setRole,
  type Choice,
  type ModelInfo,
  type ModelsStatus,
  type ProviderId,
  type Role,
} from "./ipc";
import { Chip } from "./kit";
import { button, card, field, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

interface Props {
  job: Role;
  title: string;
  description: string;
  /** Something about the choice that the user should know. */
  note?: string | undefined;
  choice: Choice | undefined;
  /** The ones that are connected. */
  providers: ModelsStatus["providers"];
  refresh: () => Promise<null>;
}

export function RolePicker({ job, title, description, note, choice, providers, refresh }: Props) {
  const heading = useId();
  const { busy, outcome, run } = useAction();
  const [choosing, setChoosing] = useState(false);
  const toggle = choosing ? "Close" : choice ? "Change" : "Choose";
  const providerName = providers.find((provider) => provider.id === choice?.provider)?.name;

  return (
    <section aria-labelledby={heading} className={card}>
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 id={heading} className="text-sm font-medium">
            {title}
          </h3>
          <p className={`mt-0.5 text-xs ${muted}`}>{description}</p>
        </div>
        <button
          type="button"
          className={choice ? quietButton : button}
          aria-expanded={choosing}
          aria-label={`${toggle} ${title}`}
          onClick={() => {
            setChoosing(!choosing);
          }}
        >
          {toggle}
        </button>
      </div>

      {choice && (
        <div className="mt-3 flex flex-wrap items-center justify-between gap-3 text-sm">
          <div>
            <p className="font-medium">
              {choice.model.name}
              {choice.tested && (
                <span className="ml-2">
                  <Chip hue="emerald" icon={Check}>
                    Tested
                  </Chip>
                </span>
              )}
            </p>
            <p className={muted}>
              {providerName ?? "This provider is no longer connected"}
              {job !== "transcriber" && ` · ${abilities(choice.model)}`}
              {choice.model.price && ` · ${price(choice.model)}`}
            </p>
            {note && <p>{note}</p>}
          </div>
          <button
            type="button"
            className={quietButton}
            disabled={busy || !providerName}
            // Every role has this button, so its name says which one it tests.
            aria-label={busy ? undefined : `Test model for ${title}`}
            title="Sends one small request. It usually costs less than a cent."
            onClick={() =>
              void run(async () => {
                try {
                  return await checkRole(job);
                } finally {
                  await refresh();
                }
              })
            }
          >
            {busy ? "Testing…" : "Test model"}
          </button>
        </div>
      )}
      <OutcomeText outcome={outcome} />

      {choosing && (
        <ModelList
          job={job}
          providers={providers}
          onChoose={async (provider, model) => {
            await setRole(job, provider, model);
            await refresh();
            setChoosing(false);
          }}
        />
      )}
    </section>
  );
}

interface ListProps {
  job: Role;
  providers: Props["providers"];
  onChoose: (provider: ProviderId, model: ModelInfo) => Promise<void>;
}

function ModelList({ job, providers, onChoose }: ListProps) {
  const { busy, outcome, run } = useAction();
  const [provider, setProvider] = useState<ProviderId | "">("");
  /** `null` until the provider has answered. */
  const [models, setModels] = useState<ModelInfo[] | null>(null);
  const [search, setSearch] = useState("");
  const [selected, setSelected] = useState("");

  const all = models ?? [];
  const suitable = all.filter((model) => suits(job, model));
  const shown = suitable.filter((model) =>
    `${model.name} ${model.id}`.toLowerCase().includes(search.trim().toLowerCase()),
  );
  const chosen = shown.find((model) => model.id === selected);

  const open = (id: ProviderId) => {
    setProvider(id);
    setModels(null);
    setSelected("");
    void run(async () => {
      setModels(knownFirst(await listModels(id, job)));
      return null;
    });
  };

  return (
    <div className="mt-4 space-y-3 border-t border-line pt-4 text-sm">
      <label className="block">
        Provider
        <select
          className={`${field} mt-1 block w-full`}
          value={provider}
          disabled={busy}
          onChange={(event) => {
            open(event.target.value as ProviderId);
          }}
        >
          <option value="" disabled>
            Choose a provider
          </option>
          {providers.map(({ id, name }) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </select>
      </label>
      {busy && <p className={muted}>Loading the models…</p>}
      {models?.length === 0 && (
        <p role="status">
          {job === "transcriber"
            ? "This provider has no models that turn speech into text. Choose another one."
            : "This provider lists no models. Choose another one."}
        </p>
      )}
      {all.length > 0 && (
        <>
          <label className="block">
            Search
            <input
              type="search"
              className={`${field} mt-1 block w-full`}
              value={search}
              onChange={(event) => {
                setSearch(event.target.value);
              }}
            />
          </label>
          <label className="block">
            Model
            <select
              size={8}
              className={`${field} mt-1 block h-auto w-full py-2`}
              value={selected}
              onChange={(event) => {
                setSelected(event.target.value);
              }}
            >
              {shown.map((model) => (
                <option key={model.id} value={model.id}>
                  {model.name}
                </option>
              ))}
            </select>
          </label>
          <p className={muted}>
            {chosen ? about(job, chosen) : `${shown.length.toString()} models shown.`}
            {suitable.length < all.length &&
              ` ${(all.length - suitable.length).toString()} are hidden because they cannot do this job.`}
          </p>
          <button
            type="button"
            className={button}
            disabled={!chosen || busy}
            onClick={() => {
              if (chosen && provider) {
                void run(async () => {
                  await onChoose(provider, chosen);
                  return null;
                });
              }
            }}
          >
            Use this model
          </button>
        </>
      )}
      <OutcomeText outcome={outcome} />
    </div>
  );
}

/**
 * Hides only models that the provider says cannot do the job. For a
 * Transcriber, the core lists nothing but models for speech.
 */
function suits(job: Role, model: ModelInfo) {
  return job !== "planner" || (model.vision !== false && model.tools !== false);
}

function about(job: Role, model: ModelInfo) {
  if (job !== "transcriber") return `${abilities(model)} · ${price(model)}`;
  // Speech is billed by its length, which the lists of prices do not cover.
  return model.price
    ? price(model)
    : "Your provider bills speech by its length. Sky-Dev does not know the price.";
}

/**
 * OpenAI lists models for speech, pictures and search as well, without saying
 * which is which. The ones with a known price are models for conversations.
 */
function knownFirst(models: ModelInfo[]) {
  return [...models].sort((a, b) => Number(b.price !== null) - Number(a.price !== null));
}

function abilities(model: ModelInfo) {
  const describe = (name: string, supported: boolean | null) =>
    `${name}: ${supported === null ? "not stated" : supported ? "yes" : "no"}`;
  return [
    describe("Pictures", model.vision),
    describe("Tools", model.tools),
    describe("Audio", model.audio),
  ].join(", ");
}

function price(model: ModelInfo) {
  if (!model.price) return "Price not known";
  const dollars = (amount: number) =>
    `$${amount.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 3 })}`;
  return `${dollars(model.price.input)} in, ${dollars(model.price.output)} out per million tokens`;
}
