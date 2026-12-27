import { CloseIcon } from "./icons";
import { clearMarks } from "./ipc";

/** The one part of the drawings that can be clicked: it takes them all away. */
export function ClearMarks() {
  return (
    <main className="grid h-screen place-items-center overflow-hidden text-sm">
      <button
        type="button"
        className="flex h-10 items-center gap-1.5 rounded-full border border-edge bg-surface pr-3 pl-4 font-medium shadow-md shadow-black/25 hover:bg-hover"
        onClick={() => void clearMarks()}
      >
        Clear marks
        <CloseIcon />
      </button>
    </main>
  );
}
