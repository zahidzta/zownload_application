#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

"use strict";

const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const TARGETS = {
  "win32-x64": { pkg: "@zahidzta/zownload-win32-x64", bin: "bin/zownload.exe" },
  "darwin-arm64": { pkg: "@zahidzta/zownload-darwin-arm64", bin: "bin/zownload" },
  "darwin-x64": { pkg: "@zahidzta/zownload-darwin-x64", bin: "bin/zownload" },
  "linux-x64": { pkg: "@zahidzta/zownload-linux-x64", bin: "bin/zownload" },
};

function resolveBinary() {
  if (process.env.ZOWNLOAD_CLI_BINARY) {
    return process.env.ZOWNLOAD_CLI_BINARY;
  }

  const key = `${process.platform}-${process.arch}`;
  const target = TARGETS[key];
  if (!target) {
    console.error(
      `Unsupported platform '${key}' for zownload. Supported targets: ${Object.keys(TARGETS).join(", ")}.`
    );
    process.exit(1);
  }

  try {
    const pkgJsonPath = require.resolve(`${target.pkg}/package.json`);
    return path.join(path.dirname(pkgJsonPath), target.bin);
  } catch {
    console.error(
      `Could not find native binary package '${target.pkg}'. Reinstall with 'npm install -g @zahidzta/zownload' (do not pass --omit=optional).`
    );
    process.exit(1);
  }
}

function ensureExecutable(binaryPath) {
  if (process.platform === "win32") {
    return;
  }
  try {
    fs.accessSync(binaryPath, fs.constants.X_OK);
  } catch {
    try {
      fs.chmodSync(binaryPath, 0o755);
    } catch {
      // Ignore chmod errors so spawnSync reports the underlying failure.
    }
  }
}

const binaryPath = resolveBinary();
ensureExecutable(binaryPath);
const result = spawnSync(binaryPath, process.argv.slice(2), {
  stdio: "inherit",
});

if (result.error) {
  console.error(`Failed to launch zownload: ${result.error.message}`);
  process.exit(1);
}

if (result.signal) {
  process.kill(process.pid, result.signal);
}

process.exit(result.status === null ? 1 : result.status);
