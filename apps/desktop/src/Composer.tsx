import { useId, useState } from "react";

import { button, field } from "./ui";

interface Props {
  label: string;
  action: string;
  busy: boolean;
  onSend: (text: string) => Promise<void>;
}

/** Enter sends, Shift+Enter starts a new line. */
export function Composer({ label, action, busy, onSend }: Props) {
  const id = useId();
  const [text, setText] = useState("");
  const canSend = text.trim() !== "" && !busy;

  const send = () => {
    if (!canSend) return;
    setText("");
    void onSend(text);
  };

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      <label htmlFor={id} className="text-sm font-medium">
        {label}
      </label>
      <div className="mt-1 flex items-end gap-2">
        <textarea
          id={id}
          rows={2}
          className={`${field} min-w-0 flex-1 resize-none`}
          value={text}
          onChange={(event) => {
            setText(event.target.value);
          }}
          onKeyDown={(event) => {
            // Enter also confirms a word in Japanese and Chinese input.
            if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault();
              send();
            }
          }}
        />
        <button type="submit" className={button} disabled={!canSend}>
          {action}
        </button>
      </div>
    </form>
  );
}
