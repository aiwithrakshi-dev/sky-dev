import { useCallback, useEffect, useState } from "react";

import { getVoiceStatus, setVoiceOptions, type VoiceOptions, type VoiceStatus } from "./ipc";
import { Switch } from "./kit";
import { OutcomeText, useAction } from "./useAction";

export interface CardProps {
  status: VoiceStatus | null;
  /** Asks the core again how things are. */
  load: () => Promise<null>;
}

/** What the pages about talking show. */
export function useVoiceStatus() {
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const { outcome, run } = useAction();

  const load = useCallback(async () => {
    setStatus(await getVoiceStatus());
    return null;
  }, []);
  useEffect(() => {
    const look = () => void run(load);
    look();
    // What it needs may have been set up elsewhere.
    window.addEventListener("focus", look);
    return () => {
      window.removeEventListener("focus", look);
    };
  }, [run, load]);
  return { status, outcome, load };
}

interface OptionProps extends CardProps {
  option: keyof VoiceOptions;
  disabled?: boolean;
  label: string;
  about: string;
}

/** One switch. All of them are saved together. */
export function OptionBox({ option, status, load, disabled = false, label, about }: OptionProps) {
  const { busy, outcome, run } = useAction();
  const choose = (isOn: boolean) =>
    void run(async () => {
      // Another switch may have been used a moment ago.
      const { hearsName, whileWorking, speaks, talksOver, showsAsleep } = await getVoiceStatus();
      try {
        await setVoiceOptions({
          ...{ hearsName, whileWorking, speaks, talksOver, showsAsleep },
          [option]: isOn,
        });
      } finally {
        await load();
      }
      return null;
    });
  return (
    <Switch
      label={label}
      about={about}
      checked={status?.[option] ?? false}
      disabled={status === null || disabled || busy}
      onChange={choose}
      below={<OutcomeText outcome={outcome} />}
    />
  );
}
