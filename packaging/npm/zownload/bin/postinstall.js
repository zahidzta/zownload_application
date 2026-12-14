#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

"use strict";

const fs = require("node:fs");
const path = require("node:path");

if (process.platform === "win32") {
  process.exit(0);
}

const TARGETS = {
  "darwin-arm64": { pkg: "@zahidzta/zownload-darwin-arm64", bin: "bin/zownload" },
  "darwin-x64": { pkg: "@zahidzta/zownload-darwin-x64", bin: "bin/zownload" },
  "linux-x64": { pkg: "@zahidzta/zownload-linux-x64", bin: "bin/zownload" },
};

const target = TARGETS[`${process.platform}-${process.arch}`];
if (!target) {
  process.exit(0);
}

try {
  const pkgJsonPath = require.resolve(`${target.pkg}/package.json`);
  const binaryPath = path.join(path.dirname(pkgJsonPath), target.bin);
  fs.chmodSync(binaryPath, 0o755);
} catch {
  // Ignore missing optional dependencies or read-only filesystems so npm install never fails.
}
