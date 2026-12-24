import { useEffect, useState } from "react";

import { Composer } from "./Composer";
import { answer, type Question } from "./ipc";
import { card, muted, quietButton } from "./ui";

export function QuestionCard({ question }: { question: Question }) {
  const reply = (text: string | null) => answer(question.id, text);

  if (question.permission) {
    return (
      <section role="alertdialog" aria-labelledby="question" className={`${card} text-sm`}>
        <h2 id="question" className="font-medium wrap-break-word">
          {question.text}
        </h2>
        <p className="mt-1">Allow this? Sky-Dev asks because {question.permission.reason}.</p>
        <Countdown seconds={question.permission.seconds} />
        <div className="mt-3 flex gap-2">
          <button type="button" className={quietButton} onClick={() => void reply(null)}>
            Do not allow
          </button>
          <button type="button" className={quietButton} onClick={() => void reply("yes")}>
            Allow once
          </button>
        </div>
      </section>
    );
  }
  return (
    <section aria-labelledby="question" className={`${card} text-sm`}>
      <h2 id="question" className="font-medium wrap-break-word">
        {question.text}
      </h2>
      <div className="mt-3">
        <Composer label="Your answer" action="Answer" busy={false} onSend={reply} />
      </div>
      <button type="button" className={`${quietButton} mt-2`} onClick={() => void reply(null)}>
        Skip
      </button>
    </section>
  );
}

/** Only shows the time. Rust decides when it is over. */
function Countdown({ seconds }: { seconds: number }) {
  const [left, setLeft] = useState(seconds);
  useEffect(() => {
    const timer = setInterval(() => {
      setLeft((left) => Math.max(0, left - 1));
    }, 1000);
    return () => {
      clearInterval(timer);
    };
  }, []);
  return (
    <p className={`mt-1 tabular-nums ${muted}`}>No answer in {left} seconds means no.</p>
  );
}
