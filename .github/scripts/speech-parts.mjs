// Fetches the ready-made libraries that listen for Sky-Dev's name, and makes sure
// that they are the right ones.
//
//   node speech-parts.mjs FOLDER TARGET...
//       TARGET is what Rust calls it, such as x86_64-pc-windows-msvc, or
//       universal-apple-darwin for both kinds of Mac. Prints what to set in the
//       environment, so that cargo takes them from FOLDER. In a workflow:
//       node .github/scripts/speech-parts.mjs speech-parts TARGET >> "$GITHUB_ENV"
//
// The build script of sherpa-onnx would download them by itself, but it does not
// look at what it gets. This does.
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, realpathSync } from "node:fs";
import { mkdir, readFile, rename, rm } from "node:fs/promises";
import path from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const LOCK = path.resolve(import.meta.dirname, "../../Cargo.lock");

/** The version of sherpa-onnx in Cargo.lock that the checksums are for. */
export const VERSION = "2.0.4";
const RELEASE = `https://github.com/k2-fsa/sherpa-onnx/releases/download/v${VERSION}`;

/** Which file the build script wants, and its SHA-256 from the page of the release. */
export const PARTS = {
  "x86_64-pc-windows-msvc": {
    file: `sherpa-onnx-v${VERSION}-win-x64-static-MT-Release-lib.tar.bz2`,
    sha256: "e20324f24f74efd6977b7b17bd21f0304e019c49f57f03fc81b40302c29a2be3",
  },
  "aarch64-pc-windows-msvc": {
    file: `sherpa-onnx-v${VERSION}-win-arm64-static-MT-Release-lib.tar.bz2`,
    sha256: "dac9004b09269b4f529e011a3db311b0d4305a72468d764d817a43b2ac8f5a2a",
  },
  "x86_64-apple-darwin": {
    file: `sherpa-onnx-v${VERSION}-osx-x64-static-lib.tar.bz2`,
    sha256: "70a47de34c8a1708d80720940b3f197fefef690fd6837e1cbb1772527041a9a2",
  },
  "aarch64-apple-darwin": {
    file: `sherpa-onnx-v${VERSION}-osx-arm64-static-lib.tar.bz2`,
    sha256: "9ad41dac6b0dec78a6750a494eb596c9eadce91e0f232bfe1b361b1ced7cd25e",
  },
};
const BOTH_MACS = ["x86_64-apple-darwin", "aarch64-apple-darwin"];

/** Something that whoever builds Sky-Dev can put right. */
export class Problem extends Error {}

/** The files for these targets, each of them once. */
export function partsFor(targets) {
  const single = targets.flatMap((target) =>
    target === "universal-apple-darwin" ? BOTH_MACS : [target],
  );
  return [...new Set(single)].map((target) => {
    if (!Object.hasOwn(PARTS, target)) {
      const known = [...Object.keys(PARTS), "universal-apple-darwin"].join(", ");
      throw new Problem(`Sky-Dev is not made for "${target}". Name one of these: ${known}.`);
    }
    return PARTS[target];
  });
}

/** Refuses to go on if Cargo.lock wants other libraries than the ones named here. */
export function checkVersion(lock) {
  const found = /^name = "sherpa-onnx-sys"\r?\nversion = "(.+)"/m.exec(lock)?.[1];
  if (found !== VERSION) {
    throw new Problem(
      `Cargo.lock has sherpa-onnx-sys ${found ?? "nowhere"}, but the checksums are for ${VERSION}. Put the new ones into .github/scripts/speech-parts.mjs.`,
    );
  }
}

async function checksum(file) {
  const hash = createHash("sha256");
  await pipeline(createReadStream(file), hash);
  return hash.digest("hex");
}

/** Whether the file is there and the right one. */
async function isHere(file, sha256) {
  try {
    return (await checksum(file)) === sha256;
  } catch (error) {
    if (error.code === "ENOENT") return false;
    throw error;
  }
}

/** Puts a file into the folder, unless it is there already. Leaves no wrong one behind. */
export async function fetchPart({ file, sha256 }, folder, from = RELEASE) {
  const target = path.join(folder, file);
  if (await isHere(target, sha256)) return "was there";
  const partial = `${target}.partial`;
  try {
    const response = await fetch(`${from}/${file}`);
    if (!response.ok) throw new Problem(`${from} did not hand out ${file} (${response.status}).`);
    await pipeline(Readable.fromWeb(response.body), createWriteStream(partial));
    const found = await checksum(partial);
    if (found !== sha256) {
      throw new Problem(
        `${file} is not the file it should be. Its SHA-256 is ${found} instead of ${sha256}. Do not build with it.`,
      );
    }
    await rename(partial, target);
  } finally {
    await rm(partial, { force: true });
  }
  return "downloaded";
}

async function main([folder, ...targets]) {
  if (!folder || targets.length === 0) {
    throw new Problem(
      "Say where to put the files, and for which targets. See the top of this file.",
    );
  }
  const parts = partsFor(targets);
  checkVersion(await readFile(LOCK, "utf8"));
  const whole = path.resolve(folder);
  await mkdir(whole, { recursive: true });
  for (const part of parts) {
    // The normal output goes into the environment.
    console.error(`${part.file}: ${await fetchPart(part, whole)}`);
  }
  console.log(`SHERPA_ONNX_ARCHIVE_DIR=${whole}`);
}

// Not in the tests. The folder may be reached through a link.
if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    await main(process.argv.slice(2));
  } catch (error) {
    if (!(error instanceof Problem)) throw error;
    console.error(`\n${error.message}\n`);
    process.exitCode = 1;
  }
}
