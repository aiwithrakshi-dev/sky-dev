import { useState } from "react";

import { Doctor } from "./Doctor";
import { General } from "./General";
import { History } from "./History";
import { Models } from "./Models";
import { Privacy } from "./Privacy";
import { Usage } from "./Usage";

const PAGES = { General, Privacy, Models, Usage, History, Doctor };
type PageName = keyof typeof PAGES;

export function SettingsWindow() {
  const [name, setName] = useState<PageName>("General");
  const Page = PAGES[name];

  return (
    <div className="flex min-h-screen">
      <nav
        aria-label="Settings"
        className="w-40 shrink-0 space-y-1 border-r border-neutral-200 p-3 dark:border-neutral-700"
      >
        {(Object.keys(PAGES) as PageName[]).map((page) => (
          <button
            key={page}
            type="button"
            aria-current={page === name ? "page" : undefined}
            className="block w-full rounded-md px-3 py-1.5 text-left text-sm hover:bg-neutral-100 aria-[current]:bg-neutral-200 aria-[current]:font-medium dark:hover:bg-neutral-800 dark:aria-[current]:bg-neutral-700"
            onClick={() => {
              setName(page);
            }}
          >
            {page}
          </button>
        ))}
      </nav>
      <main className="min-w-0 flex-1 px-8 py-6">
        <Page />
      </main>
    </div>
  );
}
