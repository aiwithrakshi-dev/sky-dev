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
  failed: `text-base leading-normal ${bad}`,
  step: "font-medium",
  note: muted,
};

/** What the user says and what Sky-Dev answers, in full. */
export function Captions({ captions, lang, onTouch, onTryAgain }: Props) {
  return (
    // Always there, so that screen readers say the changes.
    <div role="status">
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
                key={`${kind} ${text}`}
                lang={kind === "heard" || kind === "said" || kind === "failed" ? lang : undefined}
                className={`max-h-52 ${inFull} ${LOOKS[kind]}`}
              >
                {kind === "heard" && <span className="sr-only">You: </span>}
                {text}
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
