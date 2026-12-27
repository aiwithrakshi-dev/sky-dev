import { listen } from "@tauri-apps/api/event";
import {
  Check,
  Eraser,
  Eye,
  Keyboard,
  Pause,
  Play,
  Power,
  Settings,
  Sparkles,
  Square,
  type LucideIcon,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";

import {
  chooseInMenu,
  fitMenu,
  getMenuStatus,
  saveMode,
  setPrivate,
  type MenuItem,
  type MenuStatus,
  type Mode,
} from "./ipc";
import { Bar, Key } from "./kit";
import { modeOf } from "./modes";
import { muted, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";

/** In the order of the design: the more it does, the further down. Guide does nothing. */
const MODES: { id: Mode; about: string }[] = [
  { id: "preview", about: "Plans only. Sends no input." },
  { id: "background", about: "Acts inside the app. Pointer stays free." },
  { id: "control", about: "Uses your real mouse and keyboard." },
  { id: "guide", about: "Explains and points. Never clicks." },
];

/** The menu of the icon next to the clock. It closes when the user clicks elsewhere. */
export function Menu() {
  const [status, setStatus] = useState<MenuStatus | null>(null);
  const { outcome, run } = useAction();
  const menu = useRef<HTMLDivElement>(null);

  const look = useCallback(async () => {
    setStatus(await getMenuStatus());
    return null;
  }, []);
  useEffect(() => {
    void run(look);
    const event = listen("menu-opened", () => {
      void run(look);
      menu.current?.focus();
    });
    return () => {
      void event.then((stop) => {
        stop();
      });
    };
  }, [run, look]);

  const isThere = status !== null;
  useEffect(() => {
    const card = menu.current;
    if (!card || !isThere) return;
    const sizes = new ResizeObserver(() => {
      // With the room for its shadow.
      void fitMenu(card.offsetHeight + 16);
    });
    sizes.observe(card);
    return () => {
      sizes.disconnect();
    };
  }, [isThere]);

  /** The arrows go up and down, as in every menu. */
  const move = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      void chooseInMenu("nothing");
      return;
    }
    const steps = { ArrowDown: 1, ArrowUp: -1, Home: -Infinity, End: Infinity };
    if (!(event.key in steps)) return;
    event.preventDefault();
    const items = [
      ...(menu.current?.querySelectorAll<HTMLElement>("[role^=menuitem]:not(:disabled)") ?? []),
    ];
    const step = steps[event.key as keyof typeof steps];
    const now = items.indexOf(document.activeElement as HTMLElement);
    const next = Math.max(-1, Math.min(items.length, now + step));
    // From the last one it goes on with the first, and the other way round.
    const at =
      step === Infinity
        ? items.length - 1
        : step === -Infinity
          ? 0
          : (next + items.length) % items.length;
    items[at]?.focus();
  };

  if (!status) return <main />;
  const { name, running, paused, awake, today, privateApp, isPrivate } = status;
  return (
    <main className="h-screen overflow-hidden p-2 text-sm">
      <div
        ref={menu}
        role="menu"
        aria-label="Sky-Dev"
        tabIndex={-1}
        className="max-h-full overflow-y-auto rounded-2xl border border-edge bg-surface p-1.5 shadow-lg shadow-black/25 outline-none"
        onKeyDown={move}
      >
        <div role="group" aria-label="Mode">
          <p aria-hidden="true" className={`px-2.5 pt-1.5 pb-1 text-xs font-medium ${muted}`}>
            Mode
          </p>
          {MODES.map(({ id, about }) => {
            const { name = "", icon: Sign = Eye, tint = "" } = modeOf(id) ?? {};
            const isChosen = status.mode === id;
            return (
              <button
                key={id}
                type="button"
                role="menuitemradio"
                aria-checked={isChosen}
                className={`${item} ${isChosen ? "bg-hover" : ""} py-1.5`}
                onClick={() =>
                  void run(async () => {
                    await saveMode(id);
                    return look();
                  })
                }
              >
                <Sign aria-hidden="true" className={`size-4 shrink-0 ${tint}`} />
                <span className="min-w-0 flex-1">
                  <span className="block font-medium">{name}</span>
                  <span className={`block text-xs ${muted}`}>{about}</span>
                </span>
                {isChosen && <Check aria-hidden="true" className="size-4 shrink-0" />}
              </button>
            );
          })}
        </div>
        <Line />
        <Item
          does={awake ? "sleep" : "open"}
          icon={Sparkles}
          aside={!awake && <Keys of={status.shortcut} />}
        >
          {awake ? `Close ${name}` : `Open ${name}`}
        </Item>
        <Item does="type" icon={Keyboard}>
          Type…
        </Item>
        {running && (
          <>
            <Item does={paused ? "goOn" : "pause"} icon={paused ? Play : Pause}>
              {paused ? "Go on with the task" : "Pause the task"}
            </Item>
            <Item does="stop" icon={Square} aside={<Keys of="Esc+Esc" />}>
              Stop the task
            </Item>
          </>
        )}
        {status.marks && (
          <Item does="clear" icon={Eraser}>
            Clear marks
          </Item>
        )}
        <Line />
        <label className={`${item} cursor-pointer`}>
          <Eye aria-hidden="true" className="size-4 shrink-0 text-soft" />
          <span className="min-w-0 flex-1">
            <span className="block font-medium">Private mode</span>
            <span className={`block truncate text-xs ${muted}`}>
              {privateApp === null ? "See only one app that you choose" : `Sees only ${privateApp}`}
            </span>
          </span>
          <input
            type="checkbox"
            role="menuitemcheckbox"
            className={tick}
            aria-checked={isPrivate}
            checked={isPrivate}
            onChange={(event) => {
              const isOn = event.target.checked;
              void run(async () => {
                await setPrivate(isOn);
                return look();
              });
            }}
          />
        </label>
        <div className="space-y-1.5 px-2.5 py-2">
          <p className="flex justify-between text-xs">
            <span className={muted}>Today</span>
            <span className="font-mono text-soft tabular-nums">
              {today.limit === null ? today.spent : `${today.spent} of ${today.limit}`}
            </span>
          </p>
          {today.limit !== null && (
            <Bar part={today.part} {...(today.part >= 1 ? { className: "bg-red-solid" } : {})} />
          )}
        </div>
        <Line />
        {status.update !== null && (
          <Item does="update" icon={Sparkles}>
            Update to {status.update}…
          </Item>
        )}
        <Item does="settings" icon={Settings}>
          Settings…
        </Item>
        <Item does="quit" icon={Power}>
          Quit Sky-Dev
        </Item>
        <OutcomeText outcome={outcome} />
      </div>
    </main>
  );
}

const item =
  "flex w-full items-center gap-3 rounded-[10px] px-2.5 py-2 text-left hover:bg-hover focus-visible:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus";

const Line = () => <div role="separator" className="mx-2.5 my-1.5 h-px bg-line" />;

interface ItemProps {
  does: MenuItem;
  icon: LucideIcon;
  aside?: ReactNode;
  children: ReactNode;
}

const Item = ({ does, icon: Sign, aside, children }: ItemProps) => (
  <button type="button" role="menuitem" className={item} onClick={() => void chooseInMenu(does)}>
    <Sign aria-hidden="true" className="size-4 shrink-0 text-soft" />
    <span className="min-w-0 flex-1 truncate font-medium">{children}</span>
    {aside}
  </button>
);

const Keys = ({ of }: { of: string }) => (
  <span aria-hidden="true" className="flex gap-1">
    {of.split("+").map((key, index) => (
      // "Esc" is there twice.
      <Key key={index}>{key}</Key>
    ))}
  </span>
);
