// Tells the copies of Sky-Dev that people have about a newer version.
//
//   node updates.mjs release FOLDER VERSION [PUBLIC-KEY]
//       Writes latest.json and SHA256SUMS.txt for the files of a release. Every
//       file needs its signature beside it, and none is taken unseen.
//   node updates.mjs pretend FOLDER
//       For the test of an update: a key, and the settings to build an older
//       version that trusts it and asks this machine instead of GitHub.
//   node updates.mjs offer FOLDER VERSION FILE [SIGNATURE]
//       For the test: puts a file into FOLDER, and says that it is this version.
//   node updates.mjs serve FOLDER
//       For the test: hands out what is in FOLDER.
//   node updates.mjs signing FILE true|false
//       Writes the settings to build with a certificate, or without one.
//   node updates.mjs version .
//       Says which version this is.
import { execFileSync } from "node:child_process";
import { createHash, createPublicKey, verify } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(import.meta.dirname, "../..");
const APP = path.join(ROOT, "apps/desktop");
const RELEASES = "https://github.com/aiwithrakshi-dev/sky-dev/releases/download";
const PORT = 8788;

/** Which file somebody gets, by the names that the updater looks for. */
const FILES = [
  { ending: "_x64-setup.exe", for: ["windows-x86_64", "windows-x86_64-nsis"] },
  { ending: "_x64_en-US.msi", for: ["windows-x86_64-msi"] },
  { ending: "_arm64-setup.exe", for: ["windows-aarch64", "windows-aarch64-nsis"] },
  { ending: "_universal.app.tar.gz", for: ["darwin-aarch64", "darwin-x86_64"] },
];

/** A key and a signature are texts in the format of minisign, once more as Base64. */
const lines = (text) => Buffer.from(text, "base64").toString("utf8").trim().split(/\r?\n/);

/**
 * Checks what the updater checks as well: that a file was signed with the key,
 * and for this version. Throws if not.
 */
export function check(file, signature, publicKey, version) {
  const key = Buffer.from(lines(publicKey)[1] ?? "", "base64");
  const [, signed = "", comment = "", whole = ""] = lines(signature);
  const own = Buffer.from(signed, "base64");
  const trusted = comment.replace(/^trusted comment: /, "");
  if (key.length !== 42 || own.length !== 74) throw new Error("This is no key or no signature");
  if (!own.subarray(2, 10).equals(key.subarray(2, 10))) {
    throw new Error("It was signed with another key than the one the app trusts");
  }
  const ed25519 = createPublicKey({
    key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), key.subarray(10)]),
    format: "der",
    type: "spki",
  });
  const digest = createHash("blake2b512").update(file).digest();
  if (!verify(null, digest, ed25519, own.subarray(10))) {
    throw new Error("The signature is for another file");
  }
  const all = Buffer.concat([own.subarray(10), Buffer.from(trusted)]);
  if (!verify(null, all, ed25519, Buffer.from(whole, "base64"))) {
    throw new Error("Somebody has changed the signature");
  }
  const signedFor = /(?:^|\t)version:([^\t]+)/.exec(trusted)?.[1];
  if (signedFor !== version) throw new Error(`It was signed for version ${signedFor}`);
}

/**
 * What the changelog says about a version, without its heading. A sentence that goes
 * on in the next line there comes in one line, because a window has its own width.
 */
export function notesOf(changelog, version) {
  const parts = changelog.replaceAll("\r\n", "\n").split(/^## /m);
  const part = parts.find((text) => /^\S+/.exec(text)?.[0] === version);
  const notes = part?.slice(part.indexOf("\n")).trim();
  if (!notes) throw new Error(`CHANGELOG.md says nothing about ${version}`);
  return notes.replace(/(?<=\S)\n *(?![\s#-])/g, " ");
}

/** `files` are the names in the release, `sign` gives the signature of one. */
export function latest({ version, notes, date, files, sign, address }) {
  const platforms = {};
  for (const { ending, for: targets } of FILES) {
    const found = files.filter((file) => file.endsWith(ending));
    if (found.length !== 1) throw new Error(`There are ${found.length} files *${ending}, not one`);
    const entry = { url: `${address}/${found[0]}`, signature: sign(found[0]) };
    for (const target of targets) platforms[target] = entry;
  }
  return { version, notes, pub_date: date, platforms };
}

function release(folder, version, publicKey) {
  const settings = JSON.parse(readFileSync(path.join(APP, "src-tauri/tauri.conf.json"), "utf8"));
  const key = publicKey ?? settings.plugins.updater.pubkey;
  if (!key) {
    throw new Error(
      "The app has no public key yet, so nobody could update to this version. Run make-update-key.mjs first: see docs/RELEASING.md",
    );
  }
  const files = readdirSync(folder);
  const read = (file) => readFileSync(path.join(folder, file));
  const sign = (file) => {
    const signature = read(`${file}.sig`).toString("utf8").trim();
    check(read(file), signature, key, version);
    console.log(`${file} is signed for ${version}`);
    return signature;
  };
  const manifest = latest({
    version,
    notes: notesOf(readFileSync(path.join(ROOT, "CHANGELOG.md"), "utf8"), version),
    date: new Date().toISOString(),
    files,
    sign,
    address: `${RELEASES}/v${version}`,
  });
  writeFileSync(path.join(folder, "latest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  const sums = files
    .filter((file) => !file.endsWith(".sig"))
    .sort()
    .map((file) => `${createHash("sha256").update(read(file)).digest("hex")}  ${file}\n`);
  writeFileSync(path.join(folder, "SHA256SUMS.txt"), sums.join(""));
}

/** Runs the Tauri CLI, whatever the system calls its programs. */
function tauri(...args) {
  const cli = path.join(APP, "node_modules/@tauri-apps/cli/tauri.js");
  execFileSync(process.execPath, [cli, ...args], { stdio: ["ignore", "ignore", "inherit"] });
}

function pretend(folder) {
  mkdirSync(folder, { recursive: true });
  const key = path.resolve(folder, "test.key");
  tauri("signer", "generate", "--ci", "--force", "-w", key);
  const older = {
    version: "0.0.1",
    plugins: {
      updater: {
        pubkey: readFileSync(`${key}.pub`, "utf8").trim(),
        endpoints: [`http://127.0.0.1:${PORT}/latest.json`],
        dangerousInsecureTransportProtocol: true,
      },
    },
  };
  if (process.platform === "win32") older.bundle = { windows: { signCommand } };
  writeFileSync(path.join(folder, "older.json"), JSON.stringify(older, null, 2));
}

/** Tauri runs this for the program, the uninstaller and the installers. */
const signCommand = {
  cmd: "pwsh",
  args: ["-NoProfile", "-File", path.join(ROOT, ".github/scripts/sign-windows.ps1"), "%1"],
};

function offer(folder, version, file, signature = `${file}.sig`) {
  mkdirSync(folder, { recursive: true });
  const name = path.basename(file);
  copyFileSync(file, path.join(folder, name));
  const entry = {
    url: `http://127.0.0.1:${PORT}/${name}`,
    signature: readFileSync(signature, "utf8").trim(),
  };
  const targets = FILES.flatMap(({ for: targets }) => targets);
  const manifest = {
    version,
    notes: "Only a test.\nIt has two lines.",
    platforms: Object.fromEntries(targets.map((target) => [target, entry])),
  };
  writeFileSync(path.join(folder, "latest.json"), JSON.stringify(manifest));
}

function serve(folder) {
  const server = createServer((request, response) => {
    const name = path.basename(new URL(request.url, "http://localhost").pathname);
    try {
      response.end(readFileSync(path.join(folder, name)));
      console.log(`gave ${name}`);
    } catch {
      response.writeHead(404).end();
      console.log(`has no ${name}`);
    }
  });
  server.listen(PORT, "127.0.0.1", () => console.log("ready"));
}

function signing(file, isSigned) {
  const settings = isSigned === "true" ? { bundle: { windows: { signCommand } } } : {};
  writeFileSync(file, JSON.stringify(settings));
}

/** The one of the whole workspace. */
function version(root) {
  const cargo = readFileSync(path.join(root, "Cargo.toml"), "utf8");
  console.log(/^\[workspace\.package\]\s+version = "([^"]+)"/m.exec(cargo)[1]);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [command, folder, ...rest] = process.argv.slice(2);
  const commands = { release, pretend, offer, serve, signing, version };
  if (!commands[command] || !folder) throw new Error("What to do? See the top of updates.mjs");
  commands[command](folder, ...rest);
}
