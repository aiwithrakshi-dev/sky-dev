import { CloseIcon } from "./icons";
import { clearMarks } from "./ipc";

/** The one part of the drawings that can be clicked: it takes them all away. */
export function ClearMarks() {
  return (
    <main className="grid h-screen place-items-center overflow-hidden text-sm">
      <button
        type="button"
        className="flex h-10 items-center gap-1.5 rounded-full border border-neutral-300 bg-white pr-3 pl-4 font-medium shadow-md shadow-black/20 hover:bg-neutral-100 dark:border-neutral-600 dark:bg-neutral-900 dark:hover:bg-neutral-800"
        onClick={() => void clearMarks()}
      >
        Clear marks
        <CloseIcon />
      </button>
    </main>
  );
}
