import { useState } from "react";

import { Kingfisher } from "./Kingfisher";
import { Key } from "./kit";
import { Sheet, type State } from "./Sheet";
import type { Caption } from "./useCaptions";
import { bad, inFull, link, muted } from "./ui";

interface Props {
  captions: Caption[];
  state: State;
  /** It works by itself, and somebody should see that. */
  isWorking: boolean;
  showsBird: boolean;
  /** The language that both speak, such as "kn". */
  lang: string | undefined;
  /** The pointer or the keyboard has come, or has left. */
  onTouch: (isTouched: boolean) => void;
  onTryAgain: () => void;
}

const LOOKS: Record<Caption["kind"], string> = {
  warning: "text-amber-ink",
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
export function Captions({
  captions,
  state,
  isWorking,
  showsBird,
  lang,
  onTouch,
  onTryAgain,
}: Props) {
  const step = isWorking ? captions.find(({ kind }) => kind === "step") : undefined;
  const others = captions.filter((caption) => caption !== step);
  return (
    // Always there, so that screen readers say the changes. A status counts as one piece
    // otherwise, and they would say all of it with each change.
    <div role="status" aria-atomic="false">
      {captions.length > 0 && (
        <Sheet
          state={state}
          aria-label="Captions"
          footer={
            step && (
              <>
                <span className="min-w-0 flex-1">Say “stop” or “pause”, or move your mouse</span>
                <Key>Esc</Key>
                <Key>Esc</Key>
                <span>Stop</span>
              </>
            )
          }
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
            {others.map(({ kind, text }) => (
              <p
                key={kind === "said" ? kind : `${kind} ${text}`}
                lang={SPOKEN.includes(kind) ? lang : undefined}
                className={`max-h-52 ${inFull} ${LOOKS[kind]}`}
              >
                {kind === "heard" && <span className="sr-only">You: </span>}
                {kind === "said" ? <Answer text={text} /> : text}
              </p>
            ))}
            {step && (
              <div className="flex items-center gap-4">
                {showsBird && <Kingfisher className="w-22 shrink-0" />}
                <div className="min-w-0 flex-1">
                  <p aria-hidden="true" className="text-lg/7 font-semibold">
                    <span className="rainbow-word">Working</span> on it
                  </p>
                  <p className={`max-h-20 ${inFull} text-soft`}>{step.text}</p>
                </div>
              </div>
            )}
          </div>
          {captions.some(({ kind }) => kind === "failed") && (
            <button type="button" className={`${link} mt-2`} onClick={onTryAgain}>
              Try again
            </button>
          )}
        </Sheet>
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
