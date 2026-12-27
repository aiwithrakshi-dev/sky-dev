import { useEffect, useRef, useState, type ReactNode } from "react";

import { Doctor } from "./Doctor";
import { General } from "./General";
import { History } from "./History";
import { Licences } from "./Licences";
import { Models } from "./Models";
import { Privacy } from "./Privacy";
import { Usage } from "./Usage";

type PageName = "General" | "Privacy" | "Models" | "Usage" | "History" | "Doctor";

export function SettingsWindow() {
  const [name, setName] = useState<PageName>("General");
  /** The licences belong to General, which stays the current page. */
  const [licences, setLicences] = useState(false);
  /** The keyboard goes back to where the user was. */
  const focusBack = useRef(false);
  const licencesButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (licences || !focusBack.current) return;
    focusBack.current = false;
    licencesButton.current?.focus();
  }, [licences]);

  const pages: Record<PageName, ReactNode> = {
    General: (
      <General
        licencesButton={licencesButton}
        onLicences={() => {
          setLicences(true);
        }}
      />
    ),
    Privacy: <Privacy />,
    Models: <Models />,
    Usage: <Usage />,
    History: <History />,
    Doctor: <Doctor />,
  };

  return (
    <div className="flex min-h-screen">
      <nav
        aria-label="Settings"
        className="w-40 shrink-0 space-y-1 border-r border-neutral-200 p-3 dark:border-neutral-700"
      >
        {(Object.keys(pages) as PageName[]).map((page) => (
          <button
            key={page}
            type="button"
            aria-current={page === name ? "page" : undefined}
            className="block w-full rounded-md px-3 py-1.5 text-left text-sm hover:bg-neutral-100 aria-[current]:bg-neutral-200 aria-[current]:font-medium dark:hover:bg-neutral-800 dark:aria-[current]:bg-neutral-700"
            onClick={() => {
              setName(page);
              setLicences(false);
            }}
          >
            {page}
          </button>
        ))}
      </nav>
      <main className="min-w-0 flex-1 px-8 py-6">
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
      </main>
    </div>
  );
}
