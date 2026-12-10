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
    return "aarch64-apple-darwin";
  }
  if (platform === "linux" && arch === "x64") {
    return "x86_64-unknown-linux-gnu";
  }
  if (platform === "win32") {
    throw new Error(
      "Native Windows is not supported. Run kino inside WSL2 with a Vulkan/NVIDIA GPU (treated as Linux x86_64)."
    );
  }
  if (platform === "darwin" && arch === "x64") {
    throw new Error(
      "macOS Intel (x86_64) is not supported. kino requires Apple Silicon (M1 or later) for GPU rendering."
    );
  }
  if (platform === "linux" && arch === "arm64") {
    throw new Error(
      "Linux arm64 has no prebuilt GPU release. Supported prebuilt platforms: macOS Apple Silicon (darwin/arm64) and Linux x86_64 with a Vulkan GPU."
    );
  }
  throw new Error(
    `Unsupported platform ${platform}/${arch}. Supported platforms: macOS Apple Silicon (arm64) and Linux x86_64 with a Vulkan GPU (or WSL2 on Windows).`
  );
}

function cacheDir() {
  if (process.env.KINO_CACHE_DIR && process.env.KINO_CACHE_DIR.trim()) {
    return process.env.KINO_CACHE_DIR.trim();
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

async function ensureBinary() {
  if (process.env.KINO_BIN && fs.existsSync(process.env.KINO_BIN)) {
    return process.env.KINO_BIN;
  }

  const target = resolveTarget();
  const binDir = path.join(cacheDir(), "bin", `v${VERSION}-${target}`);
  const binPath = path.join(binDir, "kino");
  if (fs.existsSync(binPath)) {
    return binPath;
  }

  const stem = `kino-${VERSION}-${target}`;
  const baseUrl = `https://github.com/${REPO}/releases/download/v${VERSION}`;
  const archiveUrl = `${baseUrl}/${stem}.tar.gz`;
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
        `SHA-256 mismatch for ${stem}.tar.gz: expected ${expectedSha}, got ${actualSha}`
      );
    }

    const archivePath = path.join(tmpDir, `${stem}.tar.gz`);
    fs.writeFileSync(archivePath, archiveBuf);

    const tar = spawnSync("tar", ["-xzf", archivePath, "-C", tmpDir], {
      encoding: "utf8",
    });
    if (tar.status !== 0) {
      throw new Error(`tar extraction failed: ${tar.stderr || tar.stdout}`);
    }

    const extractedDir = path.join(tmpDir, stem);
    const extractedBin = path.join(extractedDir, "kino");
    if (!fs.existsSync(extractedBin)) {
      throw new Error(`Extracted archive missing kino binary at ${extractedBin}`);
    }
    fs.chmodSync(extractedBin, 0o755);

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

main().catch((err) => {
  process.stderr.write(`kino: ${err.message}\n`);
  process.exit(1);
});
