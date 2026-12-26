import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";

import { PARTS, Problem, VERSION, checkVersion, fetchPart, partsFor } from "./speech-parts.mjs";

const lock = (version) => `
[[package]]
name = "sherpa-onnx"
version = "${version}"

[[package]]
name = "sherpa-onnx-sys"
version = "${version}"
`;

test("every target has its own file, and a Mac for both processors has two", () => {
  const all = Object.values(PARTS);
  assert.equal(new Set(all.map(({ file }) => file)).size, all.length);
  assert.equal(new Set(all.map(({ sha256 }) => sha256)).size, all.length);
  for (const { file, sha256 } of all) {
    // The names that the build script of sherpa-onnx-sys asks for.
    assert.match(
      file,
      /^sherpa-onnx-v[\d.]+-(win|osx)-(x64|arm64)-static-(MT-Release-)?lib\.tar\.bz2$/,
    );
    assert.match(sha256, /^[\da-f]{64}$/);
  }
  const macs = partsFor(["universal-apple-darwin", "aarch64-apple-darwin"]);
  assert.deepEqual(macs, [PARTS["x86_64-apple-darwin"], PARTS["aarch64-apple-darwin"]]);
  assert.throws(() => partsFor(["riscv64gc-unknown-linux-gnu"]), Problem);
});

test("the checksums belong to the version that is built", async () => {
  checkVersion(lock(VERSION));
  assert.throws(() => checkVersion(lock("9.9.9")), /9\.9\.9/);
  assert.throws(() => checkVersion(""), Problem);
  const cargo = new URL("../../crates/wake/Cargo.toml", import.meta.url);
  assert.ok((await readFile(cargo, "utf8")).includes(`sherpa-onnx = "=${VERSION}"`));
});

test("only takes the right file, and downloads it once", async (t) => {
  const folder = await mkdtemp(path.join(tmpdir(), "speech-parts-"));
  let asked = 0;
  const server = createServer((request, response) => {
    asked += 1;
    response.statusCode = request.url === "/missing" ? 404 : 200;
    response.end("a library");
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  t.after(async () => {
    server.close();
    await rm(folder, { recursive: true });
  });
  const from = `http://127.0.0.1:${server.address().port}`;
  const sha256 = createHash("sha256").update("a library").digest("hex");

  assert.equal(await fetchPart({ file: "part", sha256 }, folder, from), "downloaded");
  assert.equal(await readFile(path.join(folder, "part"), "utf8"), "a library");
  assert.equal(await fetchPart({ file: "part", sha256 }, folder, from), "was there");
  assert.equal(asked, 1);
  // Somebody changed it since.
  await writeFile(path.join(folder, "part"), "something else");
  assert.equal(await fetchPart({ file: "part", sha256 }, folder, from), "downloaded");

  const wrong = { file: "other", sha256: "0".repeat(64) };
  await assert.rejects(fetchPart(wrong, folder, from), /Do not build with it/);
  await assert.rejects(fetchPart({ file: "missing", sha256 }, folder, from), /404/);
  assert.deepEqual(await readdir(folder), ["part"]);
});
