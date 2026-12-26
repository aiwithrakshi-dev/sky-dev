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
