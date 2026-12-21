// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { parseSha256Sums, renderAll } from "./render-manifests.mjs";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

test("parseSha256Sums accepts standard and binary prefixes and rejects duplicates or malformed digests", () => {
  const hashA = "a".repeat(64);
  const hashB = "B".repeat(64);
  const parsed = parseSha256Sums(
    `${hashA}  dist/zownload-cli-linux-x64.tar.gz\n${hashB} *zownload-cli-windows-x64.zip\n`
  );
  assert.equal(parsed.get("zownload-cli-linux-x64.tar.gz"), hashA);
  assert.equal(parsed.get("zownload-cli-windows-x64.zip"), "b".repeat(64));

  assert.throws(() => parseSha256Sums(`${hashA}  dup.zip\n${hashA}  dup.zip\n`), /Duplicate/);
  assert.throws(() => parseSha256Sums(`not-hex  bad.zip\n`), /Invalid SHA256SUMS/);
});

test("renderAll generates Homebrew, WinGet, and all five npm packages cleanly", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "zownload-cli-pkg-"));
  try {
    const sumsPath = path.join(root, "SHA256SUMS");
    const winHash = "1".repeat(64);
    const linuxHash = "2".repeat(64);
    const macX64Hash = "3".repeat(64);
    const macArmHash = "4".repeat(64);
    fs.writeFileSync(
      sumsPath,
      [
        `${winHash}  zownload-cli-windows-x64.zip`,
        `${linuxHash}  zownload-cli-linux-x64.tar.gz`,
        `${macX64Hash}  zownload-cli-macos-x64.tar.gz`,
        `${macArmHash}  zownload-cli-macos-arm64.tar.gz`,
      ].join("\n"),
      "utf8"
    );

    const binsDir = path.join(root, "bins");
    for (const [sub, bin] of [
      ["windows-x64", "zownload.exe"],
      ["linux-x64", "zownload"],
      ["macos-x64", "zownload"],
      ["macos-arm64", "zownload"],
    ]) {
      const dir = path.join(binsDir, sub);
      fs.mkdirSync(dir, { recursive: true });
      fs.writeFileSync(path.join(dir, bin), `stub-${sub}`);
    }

    const outDir = path.join(root, "out");
    const result = renderAll({
      version: "1.2.3",
      tag: "cli-v1.2.3",
      sumsPath,
      outDir,
      binsDir,
    });

    const rb = fs.readFileSync(result.homebrew, "utf8");
    assert.match(rb, /version "1\.2\.3"/);
    assert.match(rb, /cli-v1\.2\.3\/zownload-cli-macos-arm64\.tar\.gz/);
    assert.match(rb, new RegExp(`sha256 "${macArmHash}"`));
    assert.match(rb, new RegExp(`sha256 "${linuxHash}"`));
    assert.ok(!rb.includes("{{"));

    assert.equal(result.winget.length, 3);
    const installerYaml = fs.readFileSync(
      path.join(
        outDir,
        "winget/manifests/z/zahidzta/ZownloadCLI/1.2.3/zahidzta.ZownloadCLI.installer.yaml"
      ),
      "utf8"
    );
    assert.match(installerYaml, /PackageVersion: 1\.2\.3/);
    assert.match(installerYaml, /PortableCommandAlias: zownload/);
    assert.match(installerYaml, new RegExp(`InstallerSha256: ${winHash.toUpperCase()}`));
    assert.ok(!installerYaml.includes("{{"));

    const wrapperPkg = JSON.parse(
      fs.readFileSync(path.join(result.npm, "zownload/package.json"), "utf8")
    );
    assert.equal(wrapperPkg.name, "@zahidzta/zownload");
    assert.equal(wrapperPkg.version, "1.2.3");
    assert.equal(wrapperPkg.optionalDependencies["@zahidzta/zownload-win32-x64"], "1.2.3");
    assert.equal(wrapperPkg.scripts?.postinstall, "node bin/postinstall.js");
    assert.ok(wrapperPkg.files.includes("bin/postinstall.js"));
    assert.ok(fs.existsSync(path.join(result.npm, "zownload/bin/postinstall.js")));
    assert.ok(fs.existsSync(path.join(result.npm, "zownload/LICENSE")));
    assert.ok(fs.existsSync(path.join(result.npm, "@zahidzta/zownload-win32-x64/bin/zownload.exe")));
    assert.ok(fs.existsSync(path.join(result.npm, "@zahidzta/zownload-darwin-arm64/bin/zownload")));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("npm wrapper bin/zownload.js forwards arguments and exit code", () => {
  const launcher = path.join(REPO_ROOT, "packaging/npm/zownload/bin/zownload.js");
  const cliBin = path.join(REPO_ROOT, "crates/target/debug", process.platform === "win32" ? "zownload.exe" : "zownload");
  if (!fs.existsSync(cliBin)) {
    return;
  }
  const run = spawnSync(process.execPath, [launcher, "--version"], {
    env: { ...process.env, ZOWNLOAD_CLI_BINARY: cliBin },
    encoding: "utf8",
  });
  assert.equal(run.status, 0);
  const cargoToml = fs.readFileSync(path.join(REPO_ROOT, "crates/Cargo.toml"), "utf8");
  const versionMatch = cargoToml.match(/^version\s*=\s*"([^"]+)"/m);
  assert.ok(versionMatch, "version missing from crates/Cargo.toml");
  assert.equal(run.stdout.trim(), `zownload ${versionMatch[1]}`);
});

test("npm wrapper bin/postinstall.js exits cleanly with code 0", () => {
  const postinstall = path.join(REPO_ROOT, "packaging/npm/zownload/bin/postinstall.js");
  const run = spawnSync(process.execPath, [postinstall], {
    encoding: "utf8",
  });
  assert.equal(run.status, 0);
});
