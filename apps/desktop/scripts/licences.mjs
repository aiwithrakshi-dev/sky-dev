// Writes src/licences.txt: the licences of everything that is inside Sky-Dev. Most
// of them ask that their text comes with every copy of the program. People find it
// in the settings, under General.
//
//   node scripts/licences.mjs
//
// "npm run dev" and "npm run build" do this first. It asks cargo and looks into
// node_modules, so it needs nothing that a build does not need anyway.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { readdir, readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const APP = path.resolve(import.meta.dirname, "..");
const ROOT = path.resolve(APP, "../..");
const RESULT = path.join(APP, "src/licences.txt");

/** What Sky-Dev may contain. Where a package offers several, it takes the first. */
const ALLOWED = [
  "MIT",
  "Apache-2.0",
  "Apache-2.0 WITH LLVM-exception",
  "MIT-0",
  "ISC",
  // Fonts, which may be inside of an app.
  "OFL-1.1",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "Zlib",
  "0BSD",
  "BSL-1.0",
  "Unlicense",
  "CC0-1.0",
  "Unicode-3.0",
  "Unicode-DFS-2016",
  "CDLA-Permissive-2.0",
  // Asks to say where the source code is. The introduction does.
  "MPL-2.0",
];

/**
 * What is in the app, but in no package: files that the installer brings along, as
 * "resources" in tauri.conf.json says.
 */
export const FILES = [
  {
    name: "sherpa-onnx-kws-zipformer-zh-en-3M",
    version: "2025-12-20",
    licence: "Apache-2.0",
    address: "https://github.com/k2-fsa/sherpa-onnx/releases/tag/kws-models",
    folder: path.join(ROOT, "crates/wake/model"),
  },
];

/** What comes without the licence that its authors have put on it elsewhere. */
const FORGOTTEN = {
  earshot: () => usual("MIT", "2025-2026 pyke.io"),
  "sherpa-onnx-kws-zipformer-zh-en-3M": () => usual("Apache-2.0"),
  "sonora-aec3": () => usual("sonora"),
};

/** Parts with the Apache License. It names nobody, so all of them share one text. */
const apache = (parts) =>
  Object.entries(parts).map(([name, address]) => ({
    name,
    licence: "Apache-2.0",
    address,
    textIn: () => usual("Apache-2.0"),
  }));

/**
 * What others made that is inside a package, without a word about it there. A new
 * package with code in C may belong here too. Nobody compares these licences with
 * ALLOWED, so read them before you add something.
 */
const INSIDE = {
  "libsqlite3-sys": [
    {
      name: "SQLite",
      licence: "public domain",
      address: "https://sqlite.org",
      textIn: () => usual("SQLite"),
    },
  ],
  "sherpa-onnx-kws-zipformer-zh-en-3M": [
    {
      name: "CMU Pronouncing Dictionary",
      licence: "BSD-2-Clause",
      address: "https://github.com/cmusphinx/cmudict",
      textIn: (folder) => read(path.join(folder, "en.phone.licence.txt")),
    },
    {
      name: "WeSpeaker ResNet34, trained with VoxCeleb",
      licence: "CC-BY-4.0",
      address: "https://github.com/wenet-e2e/wespeaker",
      textIn: () => usual("WeSpeaker"),
    },
  ],
  // Ready-made libraries in C++. What is in those of 2.0.4 is known from the names of the
  // files in them, and from the source code of each part. Look again when there is a new
  // version. Before 2.0.0 they had espeak-ng in them, which is under the GPL.
  "sherpa-onnx-sys": [
    ...apache({
      Abseil: "https://github.com/abseil/abseil-cpp",
      CATT: "https://github.com/abjadai/catt",
      FlatBuffers: "https://github.com/google/flatbuffers",
      "Hugging Face Transformers": "https://github.com/huggingface/transformers",
      icefall: "https://github.com/k2-fsa/icefall",
      k2: "https://github.com/k2-fsa/k2",
      Kaldi: "https://github.com/kaldi-asr/kaldi",
      "kaldi-decoder": "https://github.com/k2-fsa/kaldi-decoder",
      "kaldi-hmm-gmm": "https://github.com/csukuangfj/kaldi-hmm-gmm",
      "kaldi-native-fbank": "https://github.com/csukuangfj/kaldi-native-fbank",
      kaldi_native_io: "https://github.com/csukuangfj/kaldi_native_io",
      kaldifst: "https://github.com/k2-fsa/kaldifst",
      // Its NOTICE is only about its packages for Python.
      ONNX: "https://github.com/onnx/onnx",
      OpenFst: "https://www.openfst.org",
      "simple-sentencepiece": "https://github.com/pkufool/simple-sentencepiece",
      TensorFlow: "https://github.com/tensorflow/tensorflow",
    }),
    // Libraries that sherpa-onnx is made with.
    {
      name: "Darts-clone",
      licence: "BSD-2-Clause",
      address: "https://github.com/s-yata/darts-clone",
      textIn: () => usual("BSD-2-Clause", "2008-2014, Susumu Yata. All rights reserved."),
    },
    {
      name: "hclust-cpp",
      licence: "BSD-2-Clause",
      address: "https://github.com/cdalitz/hclust-cpp",
      textIn: () =>
        usual("BSD-2-Clause", "2011 Daniel Müllner", "2018 Christoph Dalitz. All rights reserved."),
    },
    {
      name: "KISS FFT",
      licence: "BSD-3-Clause",
      address: "https://github.com/mborgerding/kissfft",
      textIn: () => usual("BSD-3-Clause", "2003-2010 Mark Borgerding. All rights reserved."),
    },
    {
      name: "ThreadPool",
      licence: "Zlib",
      address: "https://github.com/progschj/ThreadPool",
      textIn: () => usual("Zlib", "2012 Jakob Progsch, Václav Zeman"),
    },
    {
      name: "Unicode data",
      licence: "Unicode-DFS-2015",
      address: "https://www.unicode.org/ucd/",
      textIn: () => usual("Unicode-data"),
    },
    {
      name: "utf8proc",
      licence: "MIT",
      address: "https://github.com/JuliaStrings/utf8proc",
      textIn: () =>
        usual(
          "MIT",
          "2014-2021 by Steven G. Johnson, Jiahao Chen, Tony Kelman, Jonas Fonseca, and other contributors listed in the git history",
          "2009, 2013 Public Software Group e. V., Berlin, Germany",
        ),
    },
    // ONNX Runtime, and libraries that it is made with. sherpa-onnx uses two of them itself.
    {
      name: "ONNX Runtime",
      licence: "MIT",
      address: "https://github.com/microsoft/onnxruntime",
      // Its licence only names the first. The others wrote single files.
      textIn: () =>
        usual(
          "MIT",
          "Microsoft Corporation",
          "2019, 2022, Oracle and/or its affiliates. All rights reserved.",
          "Intel Corporation. All rights reserved.",
          "2023 NVIDIA Corporation",
          "2024 Arm Limited and/or its affiliates",
        ),
    },
    {
      name: "Boost.Mp11",
      licence: "BSL-1.0",
      address: "https://github.com/boostorg/mp11",
      textIn: () => usual("BSL-1.0"),
    },
    {
      name: "cpuinfo",
      licence: "BSD-2-Clause",
      address: "https://github.com/pytorch/cpuinfo",
      textIn: () =>
        usual(
          "BSD-2-Clause",
          "2019 Google LLC",
          "2017-2018 Facebook Inc.",
          "2012-2017 Georgia Institute of Technology",
          "2010-2012 Marat Dukhan. All rights reserved.",
        ),
    },
    {
      name: "date",
      licence: "MIT",
      address: "https://github.com/HowardHinnant/date",
      textIn: () =>
        usual(
          "MIT",
          "2015, 2016, 2017 Howard Hinnant",
          "2016 Adrian Colomitchi",
          "2017 Florian Dang",
          "2017 Paul Thompson",
          "2018, 2019 Tomasz Kamiński",
          "2019 Jiangang Zhuang",
        ),
    },
    {
      name: "Eigen",
      licence: "MPL-2.0",
      address: "https://gitlab.com/libeigen/eigen",
      textIn: () => usual("MPL-2.0"),
    },
    {
      name: "GSL",
      licence: "MIT",
      address: "https://github.com/microsoft/GSL",
      textIn: () => usual("MIT", "2015 Microsoft Corporation. All rights reserved."),
    },
    {
      name: "JSON for Modern C++",
      licence: "MIT",
      address: "https://github.com/nlohmann/json",
      textIn: () =>
        usual(
          "MIT",
          "2013-2025 Niels Lohmann",
          "2009 Florian Loitsch",
          "2008-2009 Björn Hoehrmann",
        ),
    },
    {
      name: "Protocol Buffers",
      licence: "BSD-3-Clause",
      address: "https://github.com/protocolbuffers/protobuf",
      textIn: () => usual("Protobuf"),
    },
    {
      name: "RE2",
      licence: "BSD-3-Clause AND dtoa",
      address: "https://github.com/google/re2",
      textIn: () => usual("RE2"),
    },
    {
      name: "SafeInt",
      licence: "MIT",
      address: "https://github.com/dcleblanc/SafeInt",
      textIn: () => usual("MIT", "2018 Microsoft"),
    },
    {
      name: "Windows Implementation Libraries",
      licence: "MIT",
      address: "https://github.com/microsoft/wil",
      textIn: () => usual("MIT", "Microsoft Corporation. All rights reserved."),
    },
    // Single files and functions that all of these have taken from elsewhere.
    {
      name: "Caffe2",
      licence: "Apache-2.0",
      address: "https://github.com/facebookarchive/caffe2",
      // The Apache License asks to pass on a NOTICE.
      textIn: async () => `${await usual("Apache-2.0")}\n\nNOTICE:\n\n${await usual("Caffe2")}`,
    },
    {
      name: "dlfcn-win32",
      licence: "MIT",
      address: "https://github.com/dlfcn-win32/dlfcn-win32",
      textIn: () =>
        usual(
          "MIT",
          "2007 Ramiro Polla",
          '2015 Tiancheng "Timothy" Gu',
          "2019 Pali Rohár",
          "2020 Ralf Habacker",
        ),
    },
    {
      name: "g3log",
      licence: "Unlicense",
      address: "https://github.com/KjellKod/g3log",
      textIn: () => usual("Unlicense"),
    },
    {
      name: "Half floats by Fabian Giesen",
      licence: "BSD without conditions",
      address: "https://gist.github.com/rygorous/2156668",
      textIn: () => usual("Half-floats"),
    },
    {
      name: "libc++",
      licence: "MIT",
      address: "https://github.com/llvm/llvm-project",
      textIn: () => usual("MIT", "2009-2014 by the contributors listed in CREDITS.TXT"),
    },
    {
      name: "LLVM",
      licence: "NCSA",
      address: "https://github.com/llvm/llvm-project",
      textIn: () => usual("LLVM"),
    },
    {
      name: "MurmurHash3 as in scikit-learn",
      licence: "BSD-3-Clause",
      address: "https://github.com/scikit-learn/scikit-learn",
      textIn: () =>
        usual("BSD-3-Clause", "2007-2026 The scikit-learn developers. All rights reserved."),
    },
    {
      name: "Pillow",
      licence: "HPND",
      address: "https://github.com/python-pillow/Pillow",
      textIn: () => usual("Pillow"),
    },
    {
      name: "Supertonic",
      licence: "MIT",
      address: "https://github.com/supertone-inc/supertonic",
      textIn: () => usual("MIT", "2025 Supertone Inc."),
    },
    {
      name: "Whisper",
      licence: "MIT",
      address: "https://github.com/openai/whisper",
      textIn: () => usual("MIT", "2022 OpenAI"),
    },
    {
      name: "whisper.cpp and ggml",
      licence: "MIT",
      address: "https://github.com/ggml-org/whisper.cpp",
      textIn: () => usual("MIT", "2023-2024 The ggml authors"),
    },
    {
      name: "XNNPACK",
      licence: "BSD-3-Clause",
      address: "https://github.com/google/XNNPACK",
      textIn: () => usual("XNNPACK"),
    },
  ],
  "sonora-agc2": [
    {
      name: "RNNoise",
      licence: "BSD-3-Clause AND BSD-2-Clause",
      address: "https://github.com/xiph/rnnoise",
      textIn: () => usual("RNNoise"),
    },
  ],
  "sonora-fft": [
    {
      name: "Ooura FFT",
      licence: "free for any purpose",
      address: "https://www.kurims.kyoto-u.ac.jp/~ooura/fft.html",
      textIn: () => usual("Ooura"),
    },
    {
      name: "PFFFT",
      licence: "NCL",
      address: "https://bitbucket.org/jpommier/pffft",
      textIn: () => usual("PFFFT"),
    },
  ],
  "webview2-com-sys": [
    {
      name: "Microsoft's WebView2 loader",
      licence: "BSD-3-Clause",
      address: "https://www.nuget.org/packages/Microsoft.Web.WebView2",
      textIn: () => usual("WebView2"),
    },
  ],
  "whisper-rs-sys": [
    {
      name: "whisper.cpp and ggml",
      licence: "MIT",
      address: "https://github.com/ggml-org/whisper.cpp",
      textIn: (folder) => read(path.join(folder, "whisper.cpp/LICENSE")),
    },
    {
      name: "YaRN",
      licence: "MIT",
      address: "https://github.com/jquesnelle/yarn",
      textIn: () => usual("MIT", "2023 Jeffrey Quesnelle and Bowen Peng"),
    },
  ],
};

const INTRODUCTION = `Sky-Dev contains the parts below. Other people wrote them and share them with everyone.

Under each name is the address where you can get the source code for free. Then comes the text of the licence. Parts with the same text are listed together. If a part offers several licences, Sky-Dev uses the one whose text is here.`;

const WITHOUT_RUST =
  "This copy of Sky-Dev was made to work on its pages, on a computer without Rust. The licences are in every copy that people can install.\n";

/** Something that whoever builds Sky-Dev can put right. */
class Problem extends Error {}

/**
 * The licences that a package is used under: MIT for "MIT OR Apache-2.0", both for
 * "MIT AND ISC". `null` if that takes one that is not allowed.
 */
export function choose(expression) {
  // Old packages write a slash and mean OR.
  const words = expression.replaceAll("/", " OR ").match(/[()]|[^\s()]+/g) ?? [];
  const next = (word) => {
    if (words[0] !== word) return false;
    words.shift();
    return true;
  };

  const one = () => {
    if (next("(")) {
      const inside = either();
      return next(")") ? inside : null;
    }
    let name = words.shift();
    if (next("WITH")) name += ` WITH ${words.shift()}`;
    return ALLOWED.includes(name) ? [name] : null;
  };
  const both = () => {
    let found = one();
    while (next("AND")) {
      const more = one();
      found = found && more && [...new Set([...found, ...more])];
    }
    return found;
  };
  const either = () => {
    let best = both();
    while (next("OR")) {
      const other = both();
      if (rank(other) < rank(best)) best = other;
    }
    return best;
  };

  const chosen = either();
  // Whatever is left over makes no sense.
  return words.length === 0 ? chosen : null;
}

const rank = (licences) =>
  licences ? Math.max(...licences.map((name) => ALLOWED.indexOf(name))) : Infinity;

/** Why a package cannot come with Sky-Dev, and what to do about it. */
export function objection({ name, version, licence }) {
  if (!licence) {
    return `${name} ${version} does not say which licence it has. Ask its authors, or use another package.`;
  }
  if (!choose(licence)) {
    return `${name} ${version} has the licence "${licence}", which scripts/licences.mjs does not allow. Read that licence. If Sky-Dev can do what it asks for, add it to ALLOWED there. If not, use another package.`;
  }
  return null;
}

const read = async (file) =>
  (await readFile(file, "utf8"))
    .replaceAll("\r\n", "\n")
    .replace(/^\s*\n/, "")
    .trimEnd();

/** The usual text of a licence, for something that comes without one. Each holder gets a line. */
async function usual(licence, ...holders) {
  const file = path.join(import.meta.dirname, "licences", `${licence}.txt`);
  if (!existsSync(file)) {
    throw new Problem(
      `A package under ${licence} comes without the text of it. Put the text into scripts/licences/${licence}.txt.`,
    );
  }
  const lines = (line) => holders.map((holder) => line.replace("{holders}", holder)).join("\n");
  return (await read(file)).replace(/^.*\{holders\}.*$/m, lines).replace(/^\s*\n/, "");
}

/** Every file in a folder and further inside, such as "src/lib.rs". */
async function filesIn(folder, inside = "") {
  const entries = await readdir(path.join(folder, inside), { withFileTypes: true });
  const files = entries.map((entry) =>
    entry.isDirectory() ? filesIn(folder, `${inside}${entry.name}/`) : inside + entry.name,
  );
  return (await Promise.all(files)).flat();
}

const ABOUT_LICENCES =
  /(^|\/)((un)?licen[cs]e|copying|copyright|notice)[^/]*$|(^|\/)licenses\/[^/]*$/i;
/** Code, and what is only for programs. */
const NO_TEXT = /\.(rs|spdx)$/i;

/** What files call the licences: "apache" for "Apache-2.0". */
const shortNames = (expression) =>
  expression
    .match(/[\w.-]+/g)
    .filter((word) => !["AND", "OR", "WITH"].includes(word))
    .map((name) => name.split("-")[0].toLowerCase());

const words = (text) => text.replace(/\s+/g, " ");

/** All that a package says about licences: its own, and those of code from others in it. */
export async function textOf({ name, licence, address, folder, authors = [] }) {
  const files = (await filesIn(folder))
    .filter((file) => ABOUT_LICENCES.test(file) && !NO_TEXT.test(file))
    .sort();
  const isOwn = (file) => /^(licenses\/)?[^/]*$/i.test(file);
  // Whoever takes MIT does not need LICENSE-APACHE.
  const chosen = choose(licence);
  const needed = shortNames(chosen.join(" "));
  const others = shortNames(licence).filter((name) => !needed.includes(name));
  const isOther = (file) => others.some((name) => file.toLowerCase().includes(name));

  const load = async (file) => ({ title: file, text: await read(path.join(folder, file)) });
  const texts = await Promise.all(files.filter((file) => isOwn(file) && !isOther(file)).map(load));
  // Some files only say "MIT OR Apache-2.0". Every real licence speaks of a warranty.
  if (!texts.some(({ text }) => /warrant/i.test(text))) {
    const names = authors.map((author) => author.replace(/ *<.*>/, "")).join(", ");
    for (const one of chosen) {
      const text = FORGOTTEN[name]?.() ?? usual(one, names || `the authors of ${address}`);
      texts.push({ title: one, text: await text });
    }
  }
  texts.push(...(await Promise.all(files.filter((file) => !isOwn(file)).map(load))));

  const different = [...Map.groupBy(texts, ({ text }) => words(text)).values()].map(
    ([first]) => first,
  );
  if (different.length === 1) return different[0].text;
  return different.map(({ title, text }) => `${title}:\n\n${text}`).join("\n\n");
}

/** Everything in one text. Parts with the same words share them. */
export function compose(parts) {
  const sorted = parts.toSorted(
    (one, other) =>
      one.name.localeCompare(other.name, "en") || one.version.localeCompare(other.version, "en"),
  );
  const blocks = [...Map.groupBy(sorted, ({ text }) => words(text)).values()].map((same) => {
    const names = same.map(
      ({ name, version, licence, address }) => `${name} ${version} (${licence})\n  ${address}`,
    );
    return `${names.join("\n")}\n\n${same[0].text}`;
  });
  return `${[INTRODUCTION, ...blocks].join(`\n\n${"-".repeat(40)}\n\n`)}\n`;
}

/** The address of a repository, as a browser wants it. */
const webAddress = (address) => address.replace(/^git\+|\.git$/g, "");

/** The Rust packages whose code is in the program, from what "cargo metadata" says. */
export function inProgram({ packages, resolve, workspace_members: own }) {
  const needs = new Map(resolve.nodes.map(({ id, deps }) => [id, deps]));
  const found = new Set(packages.filter(({ name }) => name === "sky-dev").map(({ id }) => id));
  // A set also hands out what is added on the way.
  for (const id of found) {
    for (const { pkg, dep_kinds: kinds } of needs.get(id)) {
      // The other kinds are for tests, and for the build itself.
      if (kinds.some(({ kind }) => kind === null)) found.add(pkg);
    }
  }
  return packages
    .filter(({ id }) => found.has(id) && !own.includes(id))
    .map(({ name, version, license, repository, homepage, authors, manifest_path: manifest }) => ({
      name,
      version,
      licence: license,
      address: webAddress(repository ?? homepage ?? `https://crates.io/crates/${name}`),
      authors,
      folder: path.dirname(manifest),
    }));
}

/** The npm packages whose code is in the pages. The others only help to build them. */
function inPages() {
  const load = (folder) => JSON.parse(readFileSync(path.join(folder, "package.json"), "utf8"));
  // The styles that every page begins with are from Tailwind.
  const names = new Set([...Object.keys(load(APP).dependencies), "tailwindcss"]);
  const found = [];
  for (const name of names) {
    const folder = path.join(APP, "node_modules", name);
    const { version, license, repository, homepage, dependencies = {} } = load(folder);
    const address = repository?.url ?? homepage ?? `https://www.npmjs.com/package/${name}`;
    found.push({ name, version, licence: license, address: webAddress(address), folder });
    for (const other of Object.keys(dependencies)) names.add(other);
  }
  return found;
}

/** What one of Rust's own programs answers. */
function ask(program, ...args) {
  try {
    return execFileSync(program, args, {
      cwd: ROOT,
      encoding: "utf8",
      maxBuffer: Infinity,
      stdio: ["ignore", "pipe", "inherit"],
    });
  } catch (error) {
    throw new Problem(
      error.code === "ENOENT"
        ? `The licences of the Rust packages are missing, because ${program} was not found. Install Rust from https://rustup.rs and try again.`
        : `The licences of the Rust packages are missing, because ${program} did not work. It says why above. If that is about Cargo.lock, run "cargo check" and try again.`,
    );
  }
}

/** What Rust puts into the program that Tauri builds, or else into one for this computer. */
function rust(triple) {
  const about = ask("rustc", "-vV");
  const line = (name) => new RegExp(`^${name}: (.+)$`, "m").exec(about)[1];
  const targets =
    triple === "universal-apple-darwin"
      ? ["aarch64-apple-darwin", "x86_64-apple-darwin"]
      : [triple ?? line("host")];
  const platforms = targets.flatMap((target) => ["--filter-platform", target]);
  const metadata = ask("cargo", "metadata", "--format-version", "1", "--locked", ...platforms);
  return { version: line("release"), packages: inProgram(JSON.parse(metadata)) };
}

/** A package with its text, and what others made inside it with theirs. */
export async function partsOf(one) {
  const inside = (INSIDE[one.name] ?? []).map(async ({ name, licence, address, textIn }) => ({
    name: `${name}, in ${one.name}`,
    version: one.version,
    licence,
    address,
    text: await textIn(one.folder),
  }));
  return Promise.all([{ ...one, text: await textOf(one) }, ...inside]);
}

async function main() {
  // Only there in a build by Tauri.
  const triple = process.env.TAURI_ENV_TARGET_TRIPLE;
  let program;
  try {
    program = rust(triple);
  } catch (error) {
    if (triple || !(error instanceof Problem)) throw error;
    console.warn(`${error.message} Until then, the page about licences has none.`);
    writeFileSync(RESULT, WITHOUT_RUST);
    return;
  }

  const packages = [...program.packages, ...inPages(), ...FILES];
  const objections = packages.map(objection).filter(Boolean);
  if (objections.length > 0) throw new Problem(objections.join("\n"));

  const standardLibrary = {
    name: "Rust's standard library",
    version: program.version,
    licence: "MIT OR Apache-2.0",
    address: "https://github.com/rust-lang/rust",
    text: await usual("MIT", "The Rust Project Developers (see https://thanks.rust-lang.org)"),
  };
  const parts = (await Promise.all(packages.map(partsOf))).flat();
  writeFileSync(RESULT, compose([standardLibrary, ...parts]));
  console.log(`src/licences.txt has the licences of ${packages.length} packages.`);
}

// Not in the tests. The folder may be reached through a link.
if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    await main();
  } catch (error) {
    if (!(error instanceof Problem)) throw error;
    console.error(`\n${error.message}\n`);
    process.exitCode = 1;
  }
}
