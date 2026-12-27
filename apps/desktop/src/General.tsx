import type { Ref } from "react";

import { About } from "./About";
import { Access } from "./Access";
import { openPanel } from "./ipc";
import { button } from "./ui";
import { useChoices } from "./useChoices";
import { VoiceSettings } from "./VoiceSettings";
import { Working } from "./Working";

interface Props {
  /** Opens the page with the licences. The keyboard comes back to it from there. */
  licencesButton: Ref<HTMLButtonElement>;
  onLicences: () => void;
}

export function General({ licencesButton, onLicences }: Props) {
  // All choices are saved together. With a copy in each part, one would take back
  // what another has saved.
  const { choices, outcome, save } = useChoices();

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
      <Working choices={choices} outcome={outcome} save={save} />
      <VoiceSettings />
      <About
        choices={choices}
        save={save}
        licencesButton={licencesButton}
        onLicences={onLicences}
      />
    </>
  );
}
