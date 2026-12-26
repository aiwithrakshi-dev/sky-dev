import type { Language } from "./ipc";

/** In their own script first, for everyone who does not read English. */
export const LANGUAGES: { id: Language; code: string; own: string; name: string }[] = [
  { id: "english", code: "en", own: "English", name: "English" },
  { id: "hindi", code: "hi", own: "हिन्दी", name: "Hindi" },
  { id: "kannada", code: "kn", own: "ಕನ್ನಡ", name: "Kannada" },
];

/** For the `lang` of what is said in it. */
export const codeOf = (language: Language) => LANGUAGES.find(({ id }) => id === language)?.code;
