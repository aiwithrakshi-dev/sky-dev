import { useEffect, useState } from "react";

import { getDoctorStatus, requestPermission, type Permission } from "./ipc";
import { Sheet } from "./Sheet";
import { bad, muted, quietButton } from "./ui";

const CHECK_EVERY_MS = 2000;
const NAMES: Record<Permission, string> = {
  screenRecording: "Screen Recording",
  accessibility: "Accessibility",
  inputMonitoring: "Input Monitoring",
  microphone: "Microphone",
};

/**
 * A Mac wants to be asked for each of these itself, in its own settings. This
 * lists what is still missing. On Windows there is nothing to show.
 */
export function SystemPermissions() {
  const [missing, setMissing] = useState<Permission[]>([]);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let current = true;
    const check = async () => {
      // If this fails, Doctor says what is wrong.
      const status = await getDoctorStatus().catch(() => null);
      if (!current || !status) return;
      const needed = status.permissions.filter(
        (item) => item.required && item.access !== "granted",
      );
      setMissing(needed.map((item) => item.permission));
      // They change in the system's own settings, so keep looking.
      if (needed.length > 0) timer = setTimeout(() => void check(), CHECK_EVERY_MS);
    };
    void check();
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, []);

  if (missing.length === 0) return null;
  const allow = async (permission: Permission) => {
    try {
      setProblem(await requestPermission(permission));
    } catch {
      setProblem("Sky-Dev could not open the system settings. Open them yourself, then try again.");
    }
  };
  return (
    <Sheet state={{ hue: "amber", label: "Needs your OK" }} aria-labelledby="system">
      <h2 id="system" className="text-base font-medium">
        Your computer has to allow it too
      </h2>
      <p className={`mt-1 ${muted}`}>
        Press each button and turn Sky-Dev on in the window that opens. After that, quit Sky-Dev
        from its icon next to the clock and open it again.
      </p>
      <div className="mt-3 flex flex-wrap gap-2">
        {missing.map((permission) => (
          <button
            key={permission}
            type="button"
            className={quietButton}
            onClick={() => void allow(permission)}
          >
            Allow {NAMES[permission]}
          </button>
        ))}
      </div>
      {problem && (
        <p role="alert" className={`mt-2 ${bad}`}>
          {problem}
        </p>
      )}
    </Sheet>
  );
}
