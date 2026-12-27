// @vitest-environment node
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

import { choose, compose, FILES, inProgram, objection, partsOf, textOf } from "./licences.mjs";

// This is for "node --test". "npm test" finds the file as well, with Vitest.
const { test } = process.env.VITEST ? await import("vitest") : await import("node:test");

const MIT = "Copyright (c) Ada\n\nAs it is, without warranty of any kind.";
const APACHE = "Apache License\n\nWithout warranties or conditions.";

/** Does something with a package that has these files. */
async function withFiles(files, use) {
  const folder = mkdtempSync(path.join(tmpdir(), "licences-"));
  try {
    for (const [name, text] of Object.entries(files)) {
      mkdirSync(path.dirname(path.join(folder, name)), { recursive: true });
      writeFileSync(path.join(folder, name), text);
    }
    return await use(folder);
  } finally {
    rmSync(folder, { recursive: true });
  }
}

/** What the script finds in it. */
const textWith = (files, about = {}) =>
  withFiles(files, (folder) =>
    textOf({ licence: "MIT OR Apache-2.0", address: "https://a.test", folder, ...about }),
  );

test("understands what packages say about their licence", () => {
  for (const [expression, chosen] of [
    ["Zlib", ["Zlib"]],
    ["Apache-2.0 OR ISC OR MIT", ["MIT"]],
    ["BSD-3-Clause/Apache-2.0", ["Apache-2.0"]],
    ["MIT AND ISC", ["MIT", "ISC"]],
    ["(Apache-2.0 OR MIT) AND Unicode-3.0", ["MIT", "Unicode-3.0"]],
    ["Apache-2.0 WITH LLVM-exception OR GPL-2.0", ["Apache-2.0 WITH LLVM-exception"]],
    // AND comes before OR.
    ["MIT AND GPL-3.0 OR Zlib", ["Zlib"]],
    ["MIT AND MPL-2.0 OR ISC", ["ISC"]],
    ["GPL-3.0", null],
    ["MIT AND GPL-3.0", null],
    ["GPL-2.0 WITH LLVM-exception", null],
    ["(MIT", null],
    ["MIT Zlib", null],
    ["", null],
  ]) {
    assert.deepEqual(choose(expression), chosen, expression);
  }
});

test("says which package cannot come with Sky-Dev, and what to do", () => {
  const about = { name: "far", version: "1.2.3" };
  assert.equal(objection({ ...about, licence: "MIT" }), null);
  assert.match(objection({ ...about, licence: "GPL-3.0" }), /^far 1\.2\.3 .*"GPL-3\.0".* ALLOWED/);
  assert.match(objection({ ...about, licence: null }), /^far 1\.2\.3 does not say .* another/);
});

test("takes the files about the chosen licence, and all about code from others", async () => {
  assert.equal(await textWith({ "LICENSE-MIT": MIT, "license-apache-2.0": APACHE }), MIT);
  const text = await textWith({
    "LICENSES/Apache-2.0.txt": APACHE,
    "LICENSES/MIT.txt": MIT.replaceAll("\n", "\r\n"),
    "LICENSE.spdx": "PackageName: far",
    "NOTICE.md": "Made by Ada.",
    "src/licence.rs": "fn main() {}",
    "third_party/fiat/LICENSE": "By the authors of fiat.",
    // The same as the first one.
    "vendor/COPYING": MIT.replace("\n\n", "\n"),
  });
  assert.equal(
    text,
    `LICENSES/MIT.txt:\n\n${MIT}\n\nNOTICE.md:\n\nMade by Ada.\n\nthird_party/fiat/LICENSE:\n\nBy the authors of fiat.`,
  );
});

test("writes the usual text for a package that comes without one", async () => {
  const authors = ["Ada <ada@example.org>", "Grace"];
  const named = await textWith({ "src/lib.rs": "" }, { authors });
  assert.match(named, /^MIT License\n\nCopyright \(c\) Ada, Grace\n\nPermission is hereby granted/);
  assert.match(await textWith({}), /^Copyright \(c\) the authors of https:\/\/a\.test$/m);
  // This file only names the licences.
  const pointer = await textWith({ LICENSE: "MIT OR Apache-2.0\n" }, { authors });
  assert.equal(pointer, `LICENSE:\n\nMIT OR Apache-2.0\n\nMIT:\n\n${named}`);

  const both = await textWith({}, { licence: "ISC AND MPL-2.0", authors });
  assert.match(
    both,
    /^ISC:\n\nISC License\n\nCopyright \(c\) Ada, Grace\n[^]*\n\nMPL-2\.0:\n\nMozilla/,
  );
  await assert.rejects(textWith({}, { licence: "0BSD" }), /Put the text into .*0BSD\.txt/);
});

test("knows the licence that a package has forgotten, until it brings one", async () => {
  const about = { name: "earshot", authors: ["Ada"] };
  const known = await textWith({}, about);
  assert.match(known, /^MIT License\n\nCopyright \(c\) 2025-2026 pyke\.io\n\nPermission/);
  assert.equal(await textWith({ "LICENSE-MIT": MIT }, about), MIT);
});

test("names what others made inside a package, each with its own text", async () => {
  const about = { version: "1.0.0", licence: "Apache-2.0", address: "https://a.test" };
  const partsIn = (name) =>
    withFiles({ LICENSE: APACHE }, (folder) => partsOf({ name, folder, ...about }));
  for (const name of ["sherpa-onnx-sys", "sonora-agc2", "sonora-fft"]) {
    const [own, ...inside] = await partsIn(name);
    assert.deepEqual([own.name, own.text], [name, APACHE]);
    assert.notEqual(inside.length, 0);
    assert.equal(new Set(inside.map((part) => part.name)).size, inside.length);
    for (const { text, ...part } of inside) {
      assert.doesNotMatch(text, /\{holders\}/, part.name);
      // These licences ask to keep the names of the people who made the part.
      const names = /^(MIT|BSD|Zlib)/.test(part.licence) ? /^Copyright .*\w/m : /./;
      assert.match(text, names, part.name);
    }
  }
  const { text } = (await partsIn("sherpa-onnx-sys")).find(({ name }) => /^cpuinfo/.test(name));
  assert.match(text, /^Copyright \(c\) 2019 Google LLC\nCopyright \(c\) 2017-2018 Facebook /);
});

test("has looked into this version of the ready-made libraries", () => {
  // They do not say what is in them. If this fails, look again, and bring INSIDE up to date.
  const lock = readFileSync(path.join(import.meta.dirname, "../../../Cargo.lock"), "utf8");
  assert.match(lock, /^name = "sherpa-onnx-sys"\r?\nversion = "2\.0\.4"\r?$/m);
});

test("knows whose files the installer brings along", async () => {
  const app = path.join(import.meta.dirname, "../src-tauri");
  const { bundle } = JSON.parse(readFileSync(path.join(app, "tauri.conf.json"), "utf8"));
  // Whatever is new under "resources" needs a place in FILES.
  assert.deepEqual(
    FILES.map(({ folder }) => folder),
    Object.keys(bundle.resources).map((folder) => path.resolve(app, folder)),
  );
  assert.deepEqual(FILES.map(objection), [null]);

  const [model, dictionary, voices, ...others] = (await Promise.all(FILES.map(partsOf))).flat();
  assert.match(model.text, /^ +Apache License\n/);
  assert.equal(dictionary.name, `CMU Pronouncing Dictionary, in ${model.name}`);
  assert.match(dictionary.text, /^Copyright \(C\) 1993-2015 Carnegie Mellon University\. /);
  assert.match(voices.text, /Creative Commons Attribution 4\.0/);
  assert.deepEqual(others, []);
});

test("puts parts with the same words together, in the order of their names", () => {
  const part = (name, version, text) => ({
    name,
    version,
    licence: "MIT",
    address: `https://${name}.test`,
    text,
  });
  const parts = [
    part("c", "1.0.0", MIT),
    part("B", "1.0.0", APACHE),
    part("a", "2.0.0", MIT.replaceAll(" ", "\n")),
    part("a", "1.0.0", MIT),
  ];
  const text = compose(parts);
  assert.equal(compose(parts.toReversed()), text);
  const [introduction, ...blocks] = text.split(`\n\n${"-".repeat(40)}\n\n`);
  assert.match(introduction, /source code for free/);
  assert.deepEqual(blocks, [
    `a 1.0.0 (MIT)\n  https://a.test\na 2.0.0 (MIT)\n  https://a.test\nc 1.0.0 (MIT)\n  https://c.test\n\n${MIT}`,
    `B 1.0.0 (MIT)\n  https://B.test\n\n${APACHE}\n`,
  ]);
});

test("lists only packages whose code is in the program", () => {
  const packages = ["sky-dev", "sky-core", "far", "farther", "built", "tested"].map((name) => ({
    id: name,
    name,
    version: "1.0.0",
    license: "MIT",
    repository: name === "far" ? "https://a.test/far.git" : null,
    homepage: null,
    authors: [],
    manifest_path: path.join("somewhere", name, "Cargo.toml"),
  }));
  const needs = (kinds) =>
    Object.entries(kinds).map(([pkg, all]) => ({ pkg, dep_kinds: all.map((kind) => ({ kind })) }));
  const nodes = [
    { id: "sky-dev", deps: needs({ "sky-core": [null], built: ["build"], tested: ["dev"] }) },
    { id: "sky-core", deps: needs({ far: ["build", null] }) },
    { id: "far", deps: needs({ farther: [null] }) },
    { id: "farther", deps: needs({ far: [null] }) },
    { id: "built", deps: [] },
    { id: "tested", deps: [] },
  ];
  const found = inProgram({
    packages,
    resolve: { nodes },
    workspace_members: ["sky-dev", "sky-core"],
  });
  assert.deepEqual(
    found.map(({ name, address, folder }) => [name, address, folder]),
    [
      ["far", "https://a.test/far", path.join("somewhere", "far")],
      ["farther", "https://crates.io/crates/farther", path.join("somewhere", "farther")],
    ],
  );
});

test("stops a real build on a computer without Rust", () => {
  const { status, stderr } = spawnSync(
    process.execPath,
    [path.join(import.meta.dirname, "licences.mjs")],
    {
      encoding: "utf8",
      env: { ...process.env, PATH: "", TAURI_ENV_TARGET_TRIPLE: "x86_64-pc-windows-msvc" },
    },
  );
  assert.equal(status, 1);
  assert.equal(
    stderr.trim(),
    "The licences of the Rust packages are missing, because rustc was not found. Install Rust from https://rustup.rs and try again.",
  );
});
