/**
 * Where the sound of what the user says goes. Keep it in step with
 * docs/PRIVACY.md.
 *
 * @param provider - the one that gets it, if it is a provider
 * @param here - this computer turns it into text by itself
 */
export function whereSoundGoes(provider: string | null, here: boolean) {
  if (here) return "This computer turns what you say into text, so the sound does not leave it.";
  return provider
    ? `What you say goes to ${provider}, which turns it into text.`
    : "In Settings you choose who turns what you say into text: a provider, or this computer by itself.";
}

/** The one time when the microphone is on and nobody talks to Sky-Dev. */
export const LISTENS_FOR_NAME =
  "Once you have given it a name, it also listens for that name all the time, until you switch that off. That happens on this computer only.";
