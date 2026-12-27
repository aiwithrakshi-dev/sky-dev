import { useEffect, useId, useRef, useState } from "react";

import { card, muted, quietButton } from "./ui";
import { OutcomeText } from "./useAction";

/**
 * scripts/licences.mjs writes this file before each build. A pattern also works
 * where there is none, as in the tests.
 */
const FILES = import.meta.glob<string>("./licences.txt", { query: "?raw", import: "default" });

const read = () =>
  FILES["./licences.txt"]?.() ?? Promise.reject(new Error("There is no licences.txt"));

const FAILED = {
  worked: false,
  message:
    "Sky-Dev could not open the licences. Quit Sky-Dev from its icon next to the clock, then open it again.",
};

type State = { status: "loading" } | { status: "ready"; text: string } | { status: "failed" };

interface Props {
  onBack: () => void;
  /** Gets the text, which is long. Only the tests need another one. */
  load?: () => Promise<string>;
}

/** What others wrote that is inside Sky-Dev. Their licences ask to be shown. */
export function Licences({ onBack, load = read }: Props) {
  const id = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const [state, setState] = useState<State>({ status: "loading" });

  // The button that opened this page is gone.
  useEffect(() => {
    heading.current?.focus();
  }, []);

  useEffect(() => {
    let current = true;
    load().then(
      (text) => {
        if (current) setState({ status: "ready", text });
      },
      () => {
        if (current) setState({ status: "failed" });
      },
    );
    return () => {
      current = false;
    };
  }, [load]);

  return (
    <>
      <button type="button" className={quietButton} onClick={onBack}>
        Back
      </button>
      <h1
        ref={heading}
        id={id}
        tabIndex={-1}
        className="mt-4 text-2xl/8 font-semibold outline-none"
      >
        Open-source licences
      </h1>
      <p className={`mt-2 text-sm ${muted}`}>
        Sky-Dev is made with these open-source parts. Thank you to everyone who wrote them.
      </p>
      {state.status === "loading" && <p className={`mt-4 text-sm ${muted}`}>Loading…</p>}
      <OutcomeText outcome={state.status === "failed" ? FAILED : null} />
      {state.status === "ready" && (
        <section
          aria-labelledby={id}
          // The keyboard can only scroll what it can reach.
          // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
          tabIndex={0}
          className={`${card} mt-4 h-[calc(100vh-12rem)] min-h-60 overflow-y-auto font-mono text-xs wrap-break-word whitespace-pre-wrap`}
        >
          {state.text}
        </section>
      )}
    </>
  );
}
