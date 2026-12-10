"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { extractArchive, expandZipWithPowershell } = require(process.env.KINO_TEST_WRAPPER);

const { KINO_TEST_ZIP: zip, KINO_TEST_OUT: out, KINO_TEST_EXE: exe } = process.env;
for (const [name, extract] of [
  ["tar", (dir) => extractArchive(zip, dir, "zip")],
  ["powershell", (dir) => expandZipWithPowershell(zip, dir)],
]) {
  const dir = path.join(out, name);
  fs.mkdirSync(dir, { recursive: true });
  extract(dir);
  assert.ok(fs.existsSync(path.join(dir, exe)), `${name} did not extract ${exe}`);
}
