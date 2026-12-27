import { useState } from "react";

import type { Caption } from "./useCaptions";
import { bad, inFull, link, muted, sheet } from "./ui";

interface Props {
  captions: Caption[];
  /** The language that both speak, such as "kn". */
  lang: string | undefined;
  /** The pointer or the keyboard has come, or has left. */
  onTouch: (isTouched: boolean) => void;
  onTryAgain: () => void;
}

const LOOKS: Record<Caption["kind"], string> = {
  warning: "text-amber-800 dark:text-amber-300",
  heard: `text-[15px] ${muted}`,
  said: "text-base leading-normal",
  done: "text-base leading-normal",
  failed: `text-base leading-normal ${bad}`,
  step: "font-medium",
  note: muted,
};
/** What the two say to each other is in the language that both speak. */
const SPOKEN: Caption["kind"][] = ["heard", "said", "done", "failed"];

/** What the user says and what Sky-Dev answers, in full. */
export function Captions({ captions, lang, onTouch, onTryAgain }: Props) {
  return (
    // Always there, so that screen readers say the changes. A status counts as one piece
    // otherwise, and they would say all of it with each change.
    <div role="status" aria-atomic="false">
      {captions.length > 0 && (
        // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- it only waits while somebody is there
        <section
          aria-label="Captions"
          className={sheet}
          onPointerEnter={() => {
            onTouch(true);
          }}
          onPointerLeave={() => {
            onTouch(false);
          }}
          onFocus={() => {
            onTouch(true);
          }}
          onBlur={() => {
            onTouch(false);
          }}
        >
          <div className="space-y-2">
            {captions.map(({ kind, text }) => (
              <p
                key={kind === "said" ? kind : `${kind} ${text}`}
                lang={SPOKEN.includes(kind) ? lang : undefined}
                className={`max-h-52 ${inFull} ${LOOKS[kind]}`}
              >
                {kind === "heard" && <span className="sr-only">You: </span>}
                {kind === "said" ? <Answer text={text} /> : text}
              </p>
            ))}
          </div>
          {captions.some(({ kind }) => kind === "failed") && (
            <button type="button" className={`${link} mt-2`} onClick={onTryAgain}>
              Try again
            </button>
          )}
        </section>
      )}
    </div>
  );
}

/**
 * It comes sentence by sentence. Each one gets an element of its own, so that screen
 * readers do not begin anew with every sentence.
 */
function Answer({ text }: { text: string }) {
  const [sentences, setSentences] = useState([text]);
  const before = sentences.join("");
  if (text !== before) {
    setSentences(text.startsWith(before) ? [...sentences, text.slice(before.length)] : [text]);
  }
  // None of them changes or moves once it is there.
  return sentences.map((sentence, index) => <span key={index}>{sentence}</span>);
}
