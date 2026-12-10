#!/usr/bin/env node
"use strict";

const crypto = require("crypto");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { spawn, spawnSync } = require("child_process");

const pkg = require("../package.json");
const REPO = process.env.KINO_RELEASE_REPO || "trogui/kino";
const VERSION = pkg.version;

function isRosettaTranslated() {
  if (process.platform !== "darwin" || process.arch !== "x64") return false;
  const res = spawnSync("sysctl", ["-n", "sysctl.proc_translated"], {
    encoding: "utf8",
  });
  return res.status === 0 && String(res.stdout || "").trim() === "1";
}

function resolveTarget(platform = process.platform, arch = process.arch, rosetta = isRosettaTranslated()) {
  if (platform === "darwin" && (arch === "arm64" || (arch === "x64" && rosetta))) {
    return { target: "aarch64-apple-darwin", ext: "tar.gz", binName: "kino" };
  }
  if (platform === "linux" && arch === "x64") {
    return { target: "x86_64-unknown-linux-gnu", ext: "tar.gz", binName: "kino" };
  }
  if (platform === "win32" && arch === "x64") {
    return { target: "x86_64-pc-windows-msvc", ext: "zip", binName: "kino.exe" };
  }
  if (platform === "win32") {
    throw new Error(
      `Windows ${arch} is not supported. Supported platforms: macOS Apple Silicon (arm64), Linux x86_64 with a Vulkan GPU, and Windows x86_64 (experimental) with a Vulkan GPU.`
    );
  }
  if (platform === "darwin" && arch === "x64") {
    throw new Error(
      "macOS Intel (x86_64) is not supported. kino requires Apple Silicon (M1 or later) for GPU rendering."
    );
  }
  if (platform === "linux" && arch === "arm64") {
    throw new Error(
      "Linux arm64 has no prebuilt GPU release. Supported prebuilt platforms: macOS Apple Silicon (darwin/arm64), Linux x86_64 with a Vulkan GPU, and Windows x86_64 (experimental) with a Vulkan GPU."
    );
  }
  throw new Error(
    `Unsupported platform ${platform}/${arch}. Supported platforms: macOS Apple Silicon (arm64), Linux x86_64 with a Vulkan GPU, and Windows x86_64 (experimental) with a Vulkan GPU.`
  );
}

function cacheDir() {
  if (process.env.KINO_CACHE_DIR && process.env.KINO_CACHE_DIR.trim()) {
    return process.env.KINO_CACHE_DIR.trim();
  }
  if (process.platform === "win32" && process.env.LOCALAPPDATA && process.env.LOCALAPPDATA.trim()) {
    return path.join(process.env.LOCALAPPDATA.trim(), "kino");
  }
  if (process.env.XDG_CACHE_HOME && process.env.XDG_CACHE_HOME.trim()) {
    return path.join(process.env.XDG_CACHE_HOME.trim(), "kino");
  }
  return path.join(os.homedir(), ".cache", "kino");
}

function parseSha256(text) {
  const token = String(text || "").trim().split(/\s+/)[0] || "";
  if (!/^[0-9a-fA-F]{64}$/.test(token)) {
    throw new Error(`Invalid sha256 checksum file: ${text}`);
  }
  return token.toLowerCase();
}

async function fetchBuffer(url) {
  const res = await fetch(url, { redirect: "follow" });
  if (!res.ok) {
    throw new Error(`Failed to download ${url} (HTTP ${res.status})`);
  }
  return Buffer.from(await res.arrayBuffer());
}

function systemTar() {
  if (process.platform === "win32") {
    const bundled = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "tar.exe");
    if (fs.existsSync(bundled)) return bundled;
  }
  return "tar";
}

function expandZipWithPowershell(archivePath, destDir) {
  const env = { ...process.env, KINO_PS_SRC: archivePath, KINO_PS_DEST: destDir };
  for (const key of Object.keys(env)) {
    if (key.toLowerCase() === "psmodulepath") delete env[key];
  }
  const ps = spawnSync(
    "powershell",
    [
      "-NoProfile",
      "-NonInteractive",
      "-Command",
      "$ErrorActionPreference = 'Stop'; Expand-Archive -LiteralPath $env:KINO_PS_SRC -DestinationPath $env:KINO_PS_DEST -Force",
    ],
    { encoding: "utf8", env }
  );
  if (ps.status !== 0) {
    throw new Error(`Expand-Archive failed: ${ps.stderr || ps.stdout || ps.error}`);
  }
}

function extractArchive(archivePath, tmpDir, ext) {
  const tarArgs = ext === "zip" ? ["-xf", archivePath, "-C", tmpDir] : ["-xzf", archivePath, "-C", tmpDir];
  const tar = spawnSync(systemTar(), tarArgs, { encoding: "utf8" });
  if (tar.status === 0) {
    return;
  }
  if (ext === "zip" && process.platform === "win32") {
    expandZipWithPowershell(archivePath, tmpDir);
    return;
  }
  throw new Error(`archive extraction failed: ${tar.stderr || tar.stdout || tar.error}`);
}

async function ensureBinary() {
  if (process.env.KINO_BIN && fs.existsSync(process.env.KINO_BIN)) {
    return process.env.KINO_BIN;
  }

  const { target, ext, binName } = resolveTarget();
  const binDir = path.join(cacheDir(), "bin", `v${VERSION}-${target}`);
  const binPath = path.join(binDir, binName);
  if (fs.existsSync(binPath)) {
    return binPath;
  }

  const stem = `kino-${VERSION}-${target}`;
  const baseUrl = `https://github.com/${REPO}/releases/download/v${VERSION}`;
  const archiveUrl = `${baseUrl}/${stem}.${ext}`;
  const shaUrl = `${archiveUrl}.sha256`;

  fs.mkdirSync(path.dirname(binDir), { recursive: true });
  const tmpDir = fs.mkdtempSync(path.join(path.dirname(binDir), ".tmp-"));

  try {
    process.stderr.write(`kino: downloading v${VERSION} (${target})...\n`);
    const [archiveBuf, shaBuf] = await Promise.all([
      fetchBuffer(archiveUrl),
      fetchBuffer(shaUrl),
    ]);

    const expectedSha = parseSha256(shaBuf.toString("utf8"));
    const actualSha = crypto.createHash("sha256").update(archiveBuf).digest("hex");
    if (actualSha !== expectedSha) {
      throw new Error(
        `SHA-256 mismatch for ${stem}.${ext}: expected ${expectedSha}, got ${actualSha}`
      );
    }

    const archivePath = path.join(tmpDir, `${stem}.${ext}`);
    fs.writeFileSync(archivePath, archiveBuf);

    extractArchive(archivePath, tmpDir, ext);

    const extractedDir = path.join(tmpDir, stem);
    const extractedBin = path.join(extractedDir, binName);
    if (!fs.existsSync(extractedBin)) {
      throw new Error(`Extracted archive missing ${binName} at ${extractedBin}`);
    }
    if (process.platform !== "win32") {
      fs.chmodSync(extractedBin, 0o755);
    }

    try {
      fs.renameSync(extractedDir, binDir);
    } catch (err) {
      if (!fs.existsSync(binPath)) {
        throw err;
      }
    }

    process.stderr.write(`kino: cached v${VERSION} at ${binPath}\n`);
    return binPath;
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

async function main() {
  const binPath = await ensureBinary();
  const child = spawn(binPath, process.argv.slice(2), {
    stdio: "inherit",
    env: process.env,
  });

  for (const sig of ["SIGINT", "SIGTERM"]) {
    process.on(sig, () => {
      if (!child.killed) child.kill(sig);
    });
  }

  child.on("exit", (code, signal) => {
    if (signal) {
      process.kill(process.pid, signal);
    } else {
      process.exit(code == null ? 1 : code);
    }
  });

  child.on("error", (err) => {
    process.stderr.write(`kino: failed to launch ${binPath}: ${err.message}\n`);
    process.exit(1);
  });
}

if (require.main === module) {
  main().catch((err) => {
    process.stderr.write(`kino: ${err.message}\n`);
    process.exit(1);
  });
} else {
  module.exports = { resolveTarget, parseSha256, cacheDir, extractArchive, expandZipWithPowershell };
}
