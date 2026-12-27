import { button, muted } from "./ui";

interface Props {
  receivers: string[];
  busy: boolean;
  onAgree: () => void;
}

/** Keep in step with docs/PRIVACY.md. */
export function Consent({ receivers, busy, onAgree }: Props) {
  return (
    <section aria-labelledby="consent" className="overflow-y-auto p-4 text-sm">
      <h2 id="consent" className="text-base font-semibold">
        What Sky-Dev will send
      </h2>
      <p className="mt-2">
        While a task runs, Sky-Dev takes pictures of all your displays and reads the names and
        contents of the controls in the window in front. It sends these, together with what you ask,
        to:
      </p>
      <p className="mt-2 font-medium">{receivers.join(" and ")}</p>
      <p className="mt-2">Nothing is sent to us. Between tasks, nothing is captured.</p>
      <ul className={`mt-3 list-disc space-y-1 pl-5 ${muted}`}>
        <li>Password fields are not read, and known password managers are blacked out.</li>
        <li>
          Everything else on your displays can be in the pictures. Close what you do not want to
          share.
        </li>
        <li>What the provider keeps depends on your agreement with it.</li>
        <li>Press Esc twice to stop a task at any time.</li>
      </ul>
      <button type="button" className={`${button} mt-4`} disabled={busy} onClick={onAgree}>
        I agree
      </button>
    </section>
  );
}
