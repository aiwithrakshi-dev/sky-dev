import { Pencil, Trash2 } from "lucide-react";
import { useId, useState } from "react";

import { type AppNote, type Choices } from "./ipc";
import { ChoiceSwitch } from "./General";
import { Page, Section } from "./kit";
import { button, field, ghostButton, iconButton, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

const LONGEST = 2000;
/** As many as in preferences.rs. */
const MOST_NOTES = 30;

/** What Sky-Dev is told with every task, so that nobody has to say it again. */
export function Instructions() {
  const { choices, outcome, save } = useChoices();
  return (
    <Page
      title="Instructions"
      about="What Sky-Dev follows in every task, so that you do not have to repeat it."
    >
      <OutcomeText outcome={outcome} />
      <Always choices={choices} save={save} />
      <Notes notes={choices?.appNotes ?? []} disabled={choices === null} save={save} />
      <p className={`text-xs ${muted}`}>
        Instructions cannot turn off when Sky-Dev asks you first. That is under Modes & safety.
      </p>
    </Page>
  );
}

function Always({ choices, save }: { choices: Choices | null; save: Save }) {
  const saved = choices?.instructions;
  const { busy, outcome, run } = useAction();
  const about = useId();
  /** `null` until they change something. */
  const [typed, setTyped] = useState<string | null>(null);
  const text = typed ?? saved ?? "";
  const changed = typed !== null && typed !== saved;

  return (
    <Section label="Your instructions">
      <ChoiceSwitch
        option="followsInstructions"
        label="Follow my instructions"
        about="Off keeps the text, but Sky-Dev does not use it"
        choices={choices}
        save={save}
      />
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void run(async () => {
            await save({ instructions: text });
            // They may have gone on typing.
            setTyped((newer) => (newer === text ? null : newer));
            return "Saved.";
          });
        }}
      >
        <label className="block font-medium">
          Your instructions
          <textarea
            rows={5}
            maxLength={LONGEST}
            placeholder="Write in British English. Never send anything on a Sunday."
            aria-describedby={about}
            className={`${field} mt-2 block field-sizing-content h-auto max-h-72 min-h-28 w-full py-2 font-normal`}
            disabled={saved === undefined}
            value={text}
            onChange={(event) => {
              setTyped(event.target.value);
            }}
          />
        </label>
        <div className="mt-2 flex flex-wrap items-center justify-between gap-3">
          <p id={about} className={`min-w-0 flex-1 text-xs ${muted}`}>
            <span className="font-mono tabular-nums">
              {text.length.toLocaleString("en-US")} of {LONGEST.toLocaleString("en-US")} characters
            </span>
            . Sky-Dev sends this to your AI provider with every task, so do not write a password
            here.
          </p>
          <button
            type="button"
            className={ghostButton}
            aria-label="Undo what you have changed in the instructions"
            disabled={!changed || busy}
            onClick={() => {
              setTyped(null);
            }}
          >
            Reset
          </button>
          <button
            type="submit"
            className={button}
            aria-label="Save the instructions"
            disabled={!changed || busy}
          >
            Save
          </button>
        </div>
        {/* "Saved" is about what is saved, and not about what is typed since. */}
        <OutcomeText outcome={changed && outcome?.worked ? null : outcome} />
      </form>
    </Section>
  );
}

interface NotesProps {
  notes: Choices["appNotes"];
  disabled: boolean;
  save: Save;
}

/** What only counts in one app. */
function Notes({ notes, disabled, save }: NotesProps) {
  const { busy, outcome, run } = useAction();
  /** The one that is being written. */
  const [draft, setDraft] = useState<AppNote | null>(null);
  /** The number of the one that is being changed. A new one has none. */
  const [changing, setChanging] = useState<number | null>(null);
  const stop = () => {
    setDraft(null);
    setChanging(null);
  };
  const isFull = notes.length >= MOST_NOTES;

  const keep = (appNotes: AppNote[], message: string) =>
    run(async () => {
      await save({ appNotes });
      return message;
    });

  return (
    <Section
      title="Notes for one app"
      about="Sky-Dev only follows them while it works in that app"
      action={
        draft === null && (
          <button
            type="button"
            className={quietButton}
            disabled={disabled || isFull}
            onClick={() => {
              setDraft({ app: "", note: "" });
            }}
          >
            Add a note
          </button>
        )
      }
    >
      {notes.length === 0 && draft === null && (
        <p className={muted}>None yet. For example, for Gmail: “Show me the draft first.”</p>
      )}
      {notes.map((one, index) => (
        <div key={`${one.app} ${one.note}`} className="flex flex-wrap items-center gap-3">
          <p className="w-40 shrink-0 font-medium wrap-break-word">{one.app}</p>
          <p className="min-w-40 flex-1 wrap-break-word text-soft">{one.note}</p>
          <button
            type="button"
            className={iconButton}
            title="Change"
            aria-label={`Change the note for ${one.app}: ${one.note}`}
            disabled={busy || draft !== null}
            onClick={() => {
              setDraft(one);
              setChanging(index);
            }}
          >
            <Pencil aria-hidden="true" className="size-4" />
          </button>
          <button
            type="button"
            className={`${iconButton} -ml-2`}
            title="Remove"
            aria-label={`Remove the note for ${one.app}: ${one.note}`}
            disabled={busy || draft !== null}
            onClick={() =>
              void keep(
                notes.filter((_, other) => other !== index),
                "The note is gone.",
              )
            }
          >
            <Trash2 aria-hidden="true" className="size-4" />
          </button>
        </div>
      ))}
      {draft !== null && (
        <form
          className="flex flex-wrap items-end gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            const note = { app: draft.app.trim(), note: draft.note.trim() };
            const all =
              changing === null
                ? [...notes, note]
                : notes.map((one, index) => (index === changing ? note : one));
            void keep(all, "Saved.").then((worked) => {
              if (worked) stop();
            });
          }}
        >
          <label className="w-40 text-xs font-medium">
            App
            <input
              className={`${field} mt-1 block w-full font-normal`}
              placeholder="Gmail"
              maxLength={60}
              spellCheck={false}
              // They have just asked for it.
              // eslint-disable-next-line jsx-a11y/no-autofocus
              autoFocus
              value={draft.app}
              onChange={(event) => {
                setDraft({ ...draft, app: event.target.value });
              }}
            />
          </label>
          <label className="min-w-40 flex-1 text-xs font-medium">
            What to do there
            <input
              className={`${field} mt-1 block w-full font-normal`}
              placeholder="Show me the draft first"
              maxLength={300}
              value={draft.note}
              onChange={(event) => {
                setDraft({ ...draft, note: event.target.value });
              }}
            />
          </label>
          <button type="button" className={ghostButton} onClick={stop}>
            Cancel
          </button>
          <button
            type="submit"
            className={button}
            aria-label="Save the note"
            disabled={busy || draft.app.trim() === "" || draft.note.trim() === ""}
          >
            Save
          </button>
        </form>
      )}
      <OutcomeText outcome={outcome} />
    </Section>
  );
}
