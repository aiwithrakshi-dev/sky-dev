import { useCallback, useEffect, useRef, useState } from "react";

import { getPreferences, saveChoices, type Choices, type Preferences } from "./ipc";
import { useAction } from "./useAction";

/** Resolves to everything as it is saved after the change. */
export type Save = (change: Partial<Choices>) => Promise<Choices>;

/**
 * What the user can set. All of it is saved together, so a page calls this once
 * and hands it to its parts. `outcome` is about loading. Each part shows itself
 * what came of saving.
 */
export function useChoices() {
  const [choices, setChoices] = useState<Choices | null>(null);
  const { outcome, run } = useAction();
  /** What is saved, once everything before is done. */
  const last = useRef<Promise<Choices | null>>(Promise.resolve(null));

  /**
   * One after the other, so that no change takes back the one before it. So
   * nothing has to be disabled meanwhile, which would take the keyboard from it.
   */
  const next = useCallback(async (work: (saved: Choices | null) => Promise<Choices>) => {
    const before = last.current;
    const done = before.then(work);
    last.current = done.catch(() => before);
    const saved = await done;
    setChoices(saved);
    return saved;
  }, []);

  useEffect(() => {
    // What somebody is typing is kept by the field itself.
    const load = () =>
      void run(async () => {
        await next(async () => choicesOf(await getPreferences()));
        return null;
      });
    load();
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run, next]);

  const save: Save = useCallback(
    (change) =>
      next(async (saved) =>
        saveChoices({ ...(saved ?? choicesOf(await getPreferences())), ...change }),
      ),
    [next],
  );

  return { choices, outcome, save };
}

/** The other preferences have commands of their own. */
const choicesOf = (preferences: Preferences): Choices => ({
  language: preferences.language,
  instructions: preferences.instructions,
  followsInstructions: preferences.followsInstructions,
  appNotes: preferences.appNotes,
  pace: preferences.pace,
  mostSteps: preferences.mostSteps,
  mostMinutes: preferences.mostMinutes,
  pictureSize: preferences.pictureSize,
  hiddenApps: preferences.hiddenApps,
  onlyApp: preferences.onlyApp,
  lastOnlyApp: preferences.lastOnlyApp,
  keepsHistory: preferences.keepsHistory,
  historyDays: preferences.historyDays,
  learns: preferences.learns,
  keepsPictures: preferences.keepsPictures,
  budgetCents: preferences.budgetCents,
  looksForUpdates: preferences.looksForUpdates,
  appearance: preferences.appearance,
  place: preferences.place,
  showsBird: preferences.showsBird,
  keepsCard: preferences.keepsCard,
  speechSpeed: preferences.speechSpeed,
  microphone: preferences.microphone,
});
