import { Check } from "lucide-react";
import { useEffect, useState } from "react";

import {
  getDoctorStatus,
  requestPermission,
  type DoctorStatus,
  type Permission,
  type PermissionStatus,
} from "./ipc";
import { Chip } from "./kit";
import { button, card } from "./ui";

const CHECK_EVERY_MS = 2000;

const ABOUT: Record<Permission, { name: string; reason: string }> = {
  screenRecording: {
    name: "Screen recording",
    reason: "Lets Sky-Dev see your screen. Reopen Sky-Dev after allowing it.",
  },
  accessibility: {
    name: "Accessibility",
    reason: "Lets Sky-Dev click, type and read the controls in your apps.",
  },
  microphone: { name: "Microphone", reason: "Lets you talk to Sky-Dev. You can type instead." },
  inputMonitoring: {
    name: "Input monitoring",
    reason: "Lets Sky-Dev notice when you press Esc or take over the mouse.",
  },
};

export function Permissions() {
  const [status, setStatus] = useState<DoctorStatus | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  // Permissions change in the system's own settings, so keep looking.
  useEffect(() => {
    let current = true;
    const check = () => {
      if (document.hidden) return;
      getDoctorStatus().then(
        (latest) => {
          if (current) setStatus(latest);
        },
        () => {
          if (current)
            setProblem("Sky-Dev could not read the permissions. Quit it, then reopen it.");
        },
      );
    };
    check();
    const timer = setInterval(check, CHECK_EVERY_MS);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, []);

  const allow = async (permission: Permission) => {
    try {
      setProblem(await requestPermission(permission));
    } catch {
      setProblem("Sky-Dev could not open the system settings. Open them yourself, then try again.");
    }
  };

  return (
    <section aria-labelledby="permissions">
      <h2 id="permissions" className="font-medium">
        Permissions
      </h2>
      {problem && (
        <p role="alert" className="mt-2 text-sm text-bad">
          {problem}
        </p>
      )}
      <ul className={`${card} mt-3 space-y-3`}>
        {status?.permissions.map((item) => (
          <PermissionRow key={item.permission} item={item} onAllow={allow} />
        ))}
      </ul>
      {status && status.blockedWindows.length > 0 && (
        <div className={`${card} mt-3 text-sm`}>
          <p>
            Sky-Dev cannot control these windows, because their apps run as administrator. Do those
            steps yourself, or reopen the app normally.
          </p>
          <ul className="mt-2 list-disc pl-5">
            {status.blockedWindows.map((title, index) => (
              <li key={`${title}-${index.toString()}`}>{title}</li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}

function PermissionRow({
  item,
  onAllow,
}: {
  item: PermissionStatus;
  onAllow: (permission: Permission) => Promise<void>;
}) {
  const { name, reason } = ABOUT[item.permission];
  return (
    <li className="flex items-center justify-between gap-4 text-sm">
      <div>
        <p className="font-medium">
          {name}
          {!item.required && <span className="font-normal text-faint"> (optional)</span>}
        </p>
        <p className="text-xs text-faint">{reason}</p>
      </div>
      {item.access === "granted" ? (
        <Chip hue="emerald" icon={Check}>
          Allowed
        </Chip>
      ) : (
        <button
          type="button"
          className={button}
          aria-label={`Allow ${name}`}
          onClick={() => void onAllow(item.permission)}
        >
          Allow…
        </button>
      )}
    </li>
  );
}
