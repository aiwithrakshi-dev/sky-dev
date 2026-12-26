// Makes the key that proves to every copy of Sky-Dev that an update comes from you.
// Run it once, on your own computer, from the folder of the project:
//
//   node .github/scripts/make-update-key.mjs
//
// It never shows the key. The secret half goes to a folder in your user folder, and
// to the secrets of the repository on GitHub, for the workflow that makes a release.
// The public half goes into the settings of the app.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "../..");
const APP = path.join(ROOT, "apps/desktop");
const SETTINGS = path.join(APP, "src-tauri/tauri.conf.json");
const REPOSITORY = "aiwithrakshi-dev/sky-dev";
const SECRET = "TAURI_SIGNING_PRIVATE_KEY";
const FOLDER = path.join(homedir(), "Sky-Dev update key");

const README = `This folder holds the key of Sky-Dev's updates.

- Keep a copy in a safe place, such as your password manager or a USB stick.
  Without it nobody can update the copies of Sky-Dev that people already have.
- Never send update.key to anybody, and never paste it into a chat. Whoever has it
  could put their own program on the computers of your users.
- GitHub has its own copy, as the secret ${SECRET}. It uses it to
  sign a release and never shows it again.
- update.key.pub is the public half. It is in the app, and everybody may see it.
`;

function stop(message) {
  console.error(`\n${message}\n`);
  process.exit(1);
}

const settings = readFileSync(SETTINGS, "utf8");
if (!settings.includes('"pubkey": ""')) {
  stop(
    "The app has a key already, so nothing was done. With another one, the copies that people have could never update again.",
  );
}
if (existsSync(FOLDER)) {
  stop(
    `There is a folder "${FOLDER}" already, so nothing was done. If a key in it is in use, keep it. If not, give the folder another name, then try again.`,
  );
}
try {
  execFileSync("gh", ["secret", "list", "--repo", REPOSITORY], { stdio: "ignore" });
} catch {
  stop(
    "GitHub does not answer to you here. Install the GitHub CLI if it is missing (https://cli.github.com), run: gh auth login   Then try again.",
  );
}

mkdirSync(FOLDER);
const key = path.join(FOLDER, "update.key");
const cli = path.join(APP, "node_modules/@tauri-apps/cli/tauri.js");
if (!existsSync(cli)) stop('Run "npm ci" in apps/desktop first, then try again.');
execFileSync(process.execPath, [cli, "signer", "generate", "--ci", "-w", key], {
  stdio: ["ignore", "ignore", "inherit"],
});
writeFileSync(path.join(FOLDER, "READ ME.txt"), README);
execFileSync("gh", ["secret", "set", SECRET, "--repo", REPOSITORY], {
  input: readFileSync(key),
  stdio: ["pipe", "ignore", "inherit"],
});
const publicKey = readFileSync(`${key}.pub`, "utf8").trim();
writeFileSync(SETTINGS, settings.replace('"pubkey": ""', `"pubkey": "${publicKey}"`));

console.log(`
Done.

- The key is in the folder "${FOLDER}". Keep a copy of that folder in a safe place.
- GitHub has it as a secret, to sign releases.
- The app knows the public half now. That change still has to be committed:
  apps/desktop/src-tauri/tauri.conf.json
`);
