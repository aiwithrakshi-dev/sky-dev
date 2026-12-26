import assert from "node:assert/strict";
import { generateKeyPairSync, createHash, sign } from "node:crypto";
import test from "node:test";

import { check, latest, notesOf } from "./updates.mjs";

const base64 = (text) => Buffer.from(text).toString("base64");

/** The same as "tauri signer", so that the test needs no program. */
function signer(id = "12345678") {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const raw = publicKey.export({ format: "der", type: "spki" }).subarray(12);
  const start = (kind) => Buffer.from(kind + id);
  return {
    publicKey: base64(
      `untrusted comment: minisign public key: 1\n${Buffer.concat([start("Ed"), raw]).toString("base64")}\n`,
    ),
    sign(file, version) {
      const own = sign(null, createHash("blake2b512").update(file).digest(), privateKey);
      const comment = `timestamp:1\tfile:x${version ? `\tversion:${version}` : ""}`;
      const whole = sign(null, Buffer.concat([own, Buffer.from(comment)]), privateKey);
      return base64(
        [
          "untrusted comment: signature from tauri secret key",
          Buffer.concat([start("ED"), own]).toString("base64"),
          `trusted comment: ${comment}`,
          whole.toString("base64"),
          "",
        ].join("\n"),
      );
    },
  };
}

test("takes only what was signed with the key, for this file and this version", () => {
  const [ours, theirs] = [signer(), signer("87654321")];
  const file = Buffer.from("the installer");
  const good = ours.sign(file, "1.2.3");
  check(file, good, ours.publicKey, "1.2.3");
  const changed = base64(
    Buffer.from(good, "base64").toString("utf8").replace("version:1.2.3", "version:9.9.9"),
  );
  for (const [text, given, signature, version] of [
    ["another file", Buffer.from("something else"), good, "1.2.3"],
    ["another version", file, good, "1.2.4"],
    ["another key", file, theirs.sign(file, "1.2.3"), "1.2.3"],
    ["a changed version", file, changed, "9.9.9"],
    ["no version", file, ours.sign(file), "1.2.3"],
    ["no signature", file, "", "1.2.3"],
  ]) {
    assert.throws(() => check(given, signature, ours.publicKey, version), Error, text);
  }
});

test("finds what is new in a version", () => {
  const changelog = "# Changelog\r\n\r\n## 1.10.0\r\n\r\n- Ten\r\n\r\n## 1.1.0\r\n\r\nOne.\r\n- Two\r\n";
  assert.equal(notesOf(changelog, "1.1.0"), "One.\n- Two");
  assert.equal(notesOf(changelog, "1.10.0"), "- Ten");
  assert.throws(() => notesOf(changelog, "1.1"), /nothing about 1\.1$/);
  const long = "## 1.0.0\n\nIt goes\non.\n\n- One\n  and a half\n- Two\n  - Three\n\n### Four\n\nFive\n";
  const notes = "It goes on.\n\n- One and a half\n- Two\n  - Three\n\n### Four\n\nFive";
  assert.equal(notesOf(long, "1.0.0"), notes);
});

test("has a file for every kind of computer", () => {
  const files = [
    "Sky-Dev_1.2.3_x64-setup.exe",
    "Sky-Dev_1.2.3_x64_en-US.msi",
    "Sky-Dev_1.2.3_arm64-setup.exe",
    "Sky-Dev_1.2.3_universal.app.tar.gz",
    "Sky-Dev_1.2.3_universal.dmg",
  ];
  const all = {
    version: "1.2.3",
    notes: "New.",
    date: "2026-12-26T00:00:00.000Z",
    files,
    sign: (file) => `signature of ${file}`,
    address: "https://example.com/v1.2.3",
  };
  const manifest = latest(all);
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [
    "darwin-aarch64",
    "darwin-x86_64",
    "windows-aarch64",
    "windows-aarch64-nsis",
    "windows-x86_64",
    "windows-x86_64-msi",
    "windows-x86_64-nsis",
  ]);
  assert.deepEqual(manifest.platforms["windows-x86_64-msi"], {
    url: "https://example.com/v1.2.3/Sky-Dev_1.2.3_x64_en-US.msi",
    signature: "signature of Sky-Dev_1.2.3_x64_en-US.msi",
  });
  assert.throws(() => latest({ ...all, files: files.slice(1) }), /0 files \*_x64-setup\.exe/);
});
