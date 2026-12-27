import { X } from "lucide-react";

import { clearMarks } from "./ipc";
import { Key } from "./kit";

interface Props {
  /** The task is over, and what it has explained is still there. */
  isLeft?: boolean;
}

/**
 * What the marks on the screen belong to. It is the one part of all that is drawn that
 * can be clicked: the button takes everything away.
 */
export const ClearMarks = ({ isLeft = false }: Props) => (
  <main className="grid h-screen place-items-center overflow-hidden text-sm">
    <div className="flex h-11 items-center gap-2.5 rounded-full border border-edge bg-surface pr-1.5 pl-4 shadow-md shadow-black/25">
      <span aria-hidden="true" className="size-2 rounded-full bg-violet-solid" />
      <p className="whitespace-nowrap">
        <span className="font-medium">{isLeft ? "Marks" : "Guide"}</span>
        <span className="text-faint">
          {isLeft ? " · left from the last task" : " · you click yourself"}
        </span>
      </p>
      {!isLeft && (
        <span aria-hidden="true" className="flex gap-1">
          <Key>Esc</Key>
          <Key>Esc</Key>
        </span>
      )}
      <button
        type="button"
        aria-label="Clear marks"
        className="flex h-8 items-center gap-1 rounded-full bg-hover pr-2 pl-3 font-medium hover:bg-active"
        onClick={() => void clearMarks()}
      >
        Clear
        <X aria-hidden="true" className="size-4" />
      </button>
    </div>
  </main>
);
