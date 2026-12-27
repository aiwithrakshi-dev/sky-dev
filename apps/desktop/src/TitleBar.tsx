import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";

import { Toasts } from "./useAction";

/** A Mac keeps its own title bar. The window has none on Windows, see tauri.windows.conf.json. */
const IS_WINDOWS = navigator.userAgent.includes("Windows");

/** Everything in the window of the settings, with its title and its messages. */
export function Frame({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<HTMLElement | null>(null);
  return (
    <Toasts value={toasts}>
      <div className="flex h-screen flex-col">
        {IS_WINDOWS && <TitleBar />}
        <div className="min-h-0 flex-1">{children}</div>
      </div>
      <div
        ref={setToasts}
        role="status"
        aria-atomic="false"
        className="pointer-events-none fixed right-4 bottom-4 z-10 flex flex-col items-end gap-2"
      />
    </Toasts>
  );
}

function TitleBar() {
  const own = getCurrentWindow();
  const [isLarge, setIsLarge] = useState(false);
  useEffect(() => {
    let current = true;
    const look = () => {
      own.isMaximized().then(
        (isLarge) => {
          if (current) setIsLarge(isLarge);
        },
        () => undefined,
      );
    };
    look();
    window.addEventListener("resize", look);
    return () => {
      current = false;
      window.removeEventListener("resize", look);
    };
  }, [own]);
  const press = "grid w-11 place-items-center text-soft hover:bg-hover hover:text-ink";
  return (
    <header
      data-tauri-drag-region
      className="flex h-9 shrink-0 items-stretch border-b border-line bg-subtle text-xs select-none"
    >
      <p
        data-tauri-drag-region
        className="flex min-w-0 flex-1 items-center gap-2 truncate px-3.5 text-soft"
      >
        <span aria-hidden="true" className="rainbow-dot size-2.5 shrink-0 rounded-full" />
        Sky-Dev Settings
      </p>
      {/* As in every window, the keyboard has its own ways: Alt+F4, and the Windows key. */}
      <button
        type="button"
        tabIndex={-1}
        aria-label="Minimize"
        className={press}
        onClick={() => void own.minimize()}
      >
        <Minus aria-hidden="true" className="size-4" />
      </button>
      <button
        type="button"
        tabIndex={-1}
        aria-label={isLarge ? "Restore" : "Maximize"}
        className={press}
        onClick={() => void own.toggleMaximize()}
      >
        {isLarge ? (
          <Copy aria-hidden="true" className="size-3.5 -scale-x-100" />
        ) : (
          <Square aria-hidden="true" className="size-3.5" />
        )}
      </button>
      <button
        type="button"
        tabIndex={-1}
        aria-label="Close the settings"
        className={`${press} hover:bg-danger hover:text-white`}
        onClick={() => void own.close()}
      >
        <X aria-hidden="true" className="size-4" />
      </button>
    </header>
  );
}
