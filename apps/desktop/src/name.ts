/** What people say before a name, in the three languages. */
const GREETINGS = new Set(
  "hey hi hello ok okay namaste हे हाय हेलो हैलो ओके नमस्ते ಹೇ ಹಾಯ್ ಹಲೋ ಓಕೆ ನಮಸ್ತೆ ನಮಸ್ಕಾರ".split(" "),
);

/**
 * What to call it. The name that it wakes to may be a whole phrase, such as
 * "Hey Jarvis", and nobody says "Hey Jarvis is listening".
 */
export function shortName(name: string) {
  const words = name.split(/[\s,]+/).filter((word) => word !== "");
  while (words.length > 1 && GREETINGS.has(words[0]?.toLowerCase() ?? "")) words.shift();
  return words.join(" ") || "Sky-Dev";
}

/**
 * What to say to open it. It also hears a name by itself, but finds it much more surely
 * with a "Hey" before it. Keep this in step with `to_call` in voice/wake.rs.
 */
export function callOf(name: string) {
  const [first, ...rest] = name.split(/[\s,]+/);
  if (rest.length > 0 && GREETINGS.has(first?.toLowerCase() ?? "")) return name;
  if (/[\u0900-\u097f]/.test(name)) return `हे ${name}`;
  if (/[\u0c80-\u0cff]/.test(name)) return `ಹೇ ${name}`;
  return `Hey ${name}`;
}
