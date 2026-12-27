import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  AudioLines,
  ChartColumn,
  Clock,
  FileText,
  Info,
  KeyRound,
  Layers,
  Lock,
  Mic,
  Shield,
  SlidersHorizontal,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { About } from "./About";
import { Doctor } from "./Doctor";
import { General } from "./General";
import { History } from "./History";
import { Instructions } from "./Instructions";
import { getAppInfo, isWelcomed, setWelcomed } from "./ipc";
import { Licences } from "./Licences";
import { Memory } from "./Memory";
import { Models } from "./Models";
import { NamePage } from "./NamePage";
import { Privacy } from "./Privacy";
import { Safety } from "./Safety";
import { Frame } from "./TitleBar";
import { Usage } from "./Usage";
import { VoicePage } from "./VoicePage";
import { Welcome } from "./Welcome";

const PAGES = [
  ["General", SlidersHorizontal],
  ["Providers & models", KeyRound],
  ["Modes & safety", Shield],
  ["Voice", Mic],
  ["Name & voice", AudioLines],
  ["Privacy", Lock],
  ["Instructions", FileText],
  ["Memory", Layers],
  ["Usage", ChartColumn],
  ["History", Clock],
  ["Doctor", Activity],
  ["About", Info],
] as const satisfies [string, LucideIcon][];
export type PageName = (typeof PAGES)[number][0];

export function SettingsWindow() {
  const [name, setName] = useState<PageName>("General");
  /** The licences belong to About, which stays the current page. */
  const [licences, setLicences] = useState(false);
  const [version, setVersion] = useState<string | null>(null);
  /** They are still at the first steps, or go through them once more. */
  const [isNew, setIsNew] = useState(false);
  /** The keyboard goes back to where the user was. */
  const focusBack = useRef(false);
  const licencesButton = useRef<HTMLButtonElement>(null);
  const main = useRef<HTMLElement>(null);

  useEffect(() => {
    if (licences || !focusBack.current) return;
    focusBack.current = false;
    licencesButton.current?.focus();
  }, [licences]);

  const open = (page: PageName) => {
    setName(page);
    setLicences(false);
    // Every page begins at its beginning.
    if (main.current) main.current.scrollTop = 0;
  };
  useEffect(() => {
    let current = true;
    isWelcomed().then(
      (isWelcomed) => {
        if (current) setIsNew(!isWelcomed);
      },
      // Then the settings are there, and say what is wrong.
      () => undefined,
    );
    getAppInfo().then(
      ({ version }) => {
        if (current) setVersion(version);
      },
      // The page About says what is wrong.
      () => undefined,
    );
    // The agent sends the user to the page with what is missing.
    const event = listen<string>("settings-page", ({ payload }) => {
      const page = PAGES.find(([page]) => page === payload);
      if (!page) return;
      setIsNew(false);
      open(page[0]);
    });
    return () => {
      current = false;
      void event.then((stop) => {
        stop();
      });
    };
  }, []);

  const go = (page: PageName) => () => {
    open(page);
  };
  const pages: Record<PageName, ReactNode> = {
    General: (
      <General
        onAbout={go("About")}
        onWelcome={() => {
          setIsNew(true);
        }}
      />
    ),
    "Providers & models": <Models onVoice={go("Name & voice")} />,
    "Modes & safety": <Safety />,
    Voice: <VoicePage onModels={go("Providers & models")} />,
    "Name & voice": <NamePage />,
    Privacy: <Privacy />,
    Instructions: <Instructions />,
    Memory: <Memory />,
    Usage: <Usage />,
    History: <History />,
    Doctor: <Doctor />,
    About: (
      <About
        licencesButton={licencesButton}
        onLicences={() => {
          setLicences(true);
        }}
      />
    ),
  };

  if (isNew) {
    return (
      <Frame>
        <Welcome
          onDone={() => {
            setIsNew(false);
            // If it is not saved, they see them once more the next time.
            setWelcomed().catch(() => undefined);
          }}
        />
      </Frame>
    );
  }
  return (
    <Frame>
      <div className="flex h-full">
        <nav
          aria-label="Settings"
          className="flex w-14 shrink-0 flex-col gap-0.5 overflow-y-auto border-r border-line bg-subtle p-2 min-[720px]:w-[228px] min-[720px]:p-3"
        >
          <p className="flex items-center gap-2 px-2 pt-1 pb-3 text-sm font-medium">
            <span aria-hidden="true" className="rainbow-dot size-2.5 shrink-0 rounded-full" />
            <span className="sr-only min-[720px]:not-sr-only">Sky-Dev</span>
          </p>
          {PAGES.map(([page, Sign]) => (
            <button
              key={page}
              type="button"
              title={page}
              aria-current={page === name ? "page" : undefined}
              className="flex h-9 shrink-0 items-center gap-2.5 rounded-lg px-2.5 text-left text-sm text-soft hover:bg-hover hover:text-ink aria-[current]:bg-hover aria-[current]:font-medium aria-[current]:text-ink forced-colors:aria-[current]:outline-1"
              onClick={go(page)}
            >
              <Sign aria-hidden="true" className="size-4 shrink-0" strokeWidth={1.75} />
              <span className="sr-only min-[720px]:not-sr-only">{page}</span>
            </button>
          ))}
          {version !== null && (
            <p className="mt-auto hidden px-2.5 pt-3 pb-1 font-mono text-[11px] text-faint min-[720px]:block">
              Version {version}
            </p>
          )}
        </nav>
        <main ref={main} className="relative min-w-0 flex-1 overflow-y-auto">
          <div className="mx-auto max-w-[890px] px-5 py-7 min-[720px]:px-8">
            {licences && (
              <Licences
                onBack={() => {
                  focusBack.current = true;
                  setLicences(false);
                }}
              />
            )}
            {/* Only out of sight, so that nothing is lost that was typed there. */}
            <div hidden={licences}>{pages[name]}</div>
          </div>
        </main>
      </div>
    </Frame>
  );
}
