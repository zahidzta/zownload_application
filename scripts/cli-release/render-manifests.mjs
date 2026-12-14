// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

const REQUIRED_ARCHIVES = {
  windowsX64: "zownload-cli-windows-x64.zip",
  linuxX64: "zownload-cli-linux-x64.tar.gz",
  macosX64: "zownload-cli-macos-x64.tar.gz",
  macosArm64: "zownload-cli-macos-arm64.tar.gz",
};

const NPM_PLATFORM_PACKAGES = [
  {
    name: "@zahidzta/zownload-win32-x64",
    os: ["win32"],
    cpu: ["x64"],
    srcSubdir: "windows-x64",
    binName: "zownload.exe",
    executable: false,
  },
  {
    name: "@zahidzta/zownload-darwin-arm64",
    os: ["darwin"],
    cpu: ["arm64"],
    srcSubdir: "macos-arm64",
    binName: "zownload",
    executable: true,
  },
  {
    name: "@zahidzta/zownload-darwin-x64",
    os: ["darwin"],
    cpu: ["x64"],
    srcSubdir: "macos-x64",
    binName: "zownload",
    executable: true,
  },
  {
    name: "@zahidzta/zownload-linux-x64",
    os: ["linux"],
    cpu: ["x64"],
    srcSubdir: "linux-x64",
    binName: "zownload",
    executable: true,
  },
];

export function parseSha256Sums(content) {
  const map = new Map();
  for (const rawLine of content.split(/\r?\n/u)) {
    const line = rawLine.trim();
    if (!line) continue;
    const match = /^([0-9a-fA-F]{64})\s+\*?(.+)$/u.exec(line);
    if (!match) {
      throw new Error(`Invalid SHA256SUMS line: ${line}`);
    }
    const digest = match[1].toLowerCase();
    const filename = path.posix.basename(match[2].trim().replaceAll("\\", "/"));
    if (map.has(filename)) {
      throw new Error(`Duplicate SHA256SUMS entry for '${filename}'`);
    }
    map.set(filename, digest);
  }
  return map;
}

function requireDigest(sums, filename) {
  const digest = sums.get(filename);
  if (!digest) {
    throw new Error(`Missing SHA-256 digest for '${filename}'`);
  }
  return digest;
}

function applyTemplate(template, vars) {
  let rendered = template;
  for (const [key, value] of Object.entries(vars)) {
    rendered = rendered.replaceAll(`{{${key}}}`, String(value));
  }
  const leftover = /\{\{[^}]+\}\}/u.exec(rendered);
  if (leftover) {
    throw new Error(`Unresolved template placeholder: ${leftover[0]}`);
  }
  return rendered;
}

function ensureValidVersion(version) {
  if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/u.test(version)) {
    throw new Error(`Invalid semver version '${version}'`);
  }
}

export function renderHomebrew({ version, tag, repo, sums, outDir, root = REPO_ROOT }) {
  const templatePath = path.join(root, "packaging/homebrew/zownload.rb.tmpl");
  const template = fs.readFileSync(templatePath, "utf8");
  const rendered = applyTemplate(template, {
    VERSION: version,
    TAG: tag,
    REPO: repo,
    SHA256_MACOS_ARM64: requireDigest(sums, REQUIRED_ARCHIVES.macosArm64),
    SHA256_MACOS_X64: requireDigest(sums, REQUIRED_ARCHIVES.macosX64),
    SHA256_LINUX_X64: requireDigest(sums, REQUIRED_ARCHIVES.linuxX64),
  });

  const targetPath = path.join(outDir, "homebrew/Formula/zownload.rb");
  fs.mkdirSync(path.dirname(targetPath), { recursive: true });
  fs.writeFileSync(targetPath, rendered, "utf8");
  return targetPath;
}

export function renderWinget({ version, tag, repo, sums, outDir, root = REPO_ROOT }) {
  const winShaUpper = requireDigest(sums, REQUIRED_ARCHIVES.windowsX64).toUpperCase();
  const vars = {
    VERSION: version,
    TAG: tag,
    REPO: repo,
    SHA256_WINDOWS_X64_UPPER: winShaUpper,
  };

  const files = [
    "zahidzta.ZownloadCLI.yaml",
    "zahidzta.ZownloadCLI.locale.en-US.yaml",
    "zahidzta.ZownloadCLI.installer.yaml",
  ];
  const manifestDir = path.join(
    outDir,
    "winget/manifests/z/zahidzta/ZownloadCLI",
    version
  );
  fs.mkdirSync(manifestDir, { recursive: true });

  const written = [];
  for (const file of files) {
    const templatePath = path.join(root, "packaging/winget", `${file}.tmpl`);
    const template = fs.readFileSync(templatePath, "utf8");
    const rendered = applyTemplate(template, vars);
    const outPath = path.join(manifestDir, file);
    fs.writeFileSync(outPath, rendered, "utf8");
    written.push(outPath);
  }
  return written;
}

export function stageNpmPackages({ version, binsDir, outDir, repo, root = REPO_ROOT }) {
  const npmOut = path.join(outDir, "npm");
  const licensePath = path.join(root, "LICENSE");
  const wrapperSrc = path.join(root, "packaging/npm/zownload");
  const wrapperPkg = JSON.parse(
    fs.readFileSync(path.join(wrapperSrc, "package.json"), "utf8")
  );

  wrapperPkg.version = version;
  wrapperPkg.repository = { type: "git", url: `git+https://github.com/${repo}.git` };
  wrapperPkg.homepage = `https://github.com/${repo}`;
  wrapperPkg.bugs = { url: `https://github.com/${repo}/issues` };
  wrapperPkg.optionalDependencies = {};

  for (const target of NPM_PLATFORM_PACKAGES) {
    wrapperPkg.optionalDependencies[target.name] = version;
    const srcBin = path.join(binsDir, target.srcSubdir, target.binName);
    if (!fs.existsSync(srcBin)) {
      throw new Error(`Missing binary for npm package ${target.name}: ${srcBin}`);
    }

    const pkgDir = path.join(npmOut, target.name);
    const binDir = path.join(pkgDir, "bin");
    fs.mkdirSync(binDir, { recursive: true });

    const destBin = path.join(binDir, target.binName);
    fs.copyFileSync(srcBin, destBin);
    if (target.executable && process.platform !== "win32") {
      fs.chmodSync(destBin, 0o755);
    }
    fs.copyFileSync(licensePath, path.join(pkgDir, "LICENSE"));

    const pkgManifest = {
      name: target.name,
      version,
      description: `Prebuilt ${target.srcSubdir} binary for zownload`,
      license: "GPL-3.0-or-later",
      os: target.os,
      cpu: target.cpu,
      files: [`bin/${target.binName}`, "LICENSE"],
      repository: wrapperPkg.repository,
      homepage: wrapperPkg.homepage,
    };
    fs.writeFileSync(
      path.join(pkgDir, "package.json"),
      `${JSON.stringify(pkgManifest, null, 2)}\n`,
      "utf8"
    );
  }

  const wrapperOut = path.join(npmOut, "zownload");
  fs.mkdirSync(path.join(wrapperOut, "bin"), { recursive: true });
  fs.writeFileSync(
    path.join(wrapperOut, "package.json"),
    `${JSON.stringify(wrapperPkg, null, 2)}\n`,
    "utf8"
  );
  const binScriptOut = path.join(wrapperOut, "bin/zownload.js");
  fs.copyFileSync(path.join(wrapperSrc, "bin/zownload.js"), binScriptOut);
  const postinstallOut = path.join(wrapperOut, "bin/postinstall.js");
  fs.copyFileSync(path.join(wrapperSrc, "bin/postinstall.js"), postinstallOut);
  if (process.platform !== "win32") {
    fs.chmodSync(binScriptOut, 0o755);
    fs.chmodSync(postinstallOut, 0o755);
  }
  fs.copyFileSync(path.join(wrapperSrc, "README.md"), path.join(wrapperOut, "README.md"));
  fs.copyFileSync(licensePath, path.join(wrapperOut, "LICENSE"));

  return npmOut;
}

export function renderAll({
  version,
  tag,
  sumsPath,
  outDir,
  repo = "zahidzta/zownload_application",
  binsDir = null,
  root = REPO_ROOT,
}) {
  ensureValidVersion(version);
  if (!tag || !tag.trim()) {
    throw new Error("Missing --tag");
  }
  const sums = parseSha256Sums(fs.readFileSync(sumsPath, "utf8"));
  const homebrew = renderHomebrew({ version, tag, repo, sums, outDir, root });
  const winget = renderWinget({ version, tag, repo, sums, outDir, root });
  const npm = binsDir
    ? stageNpmPackages({ version, binsDir, outDir, repo, root })
    : null;
  return { homebrew, winget, npm };
}

function parseCliArgs(argv) {
  const opts = { repo: "zahidzta/zownload_application", binsDir: null };
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    const next = argv[i + 1];
    if (!next) {
      throw new Error(`Missing value for ${flag}`);
    }
    switch (flag) {
      case "--version":
        opts.version = next;
        break;
      case "--tag":
        opts.tag = next;
        break;
      case "--sums":
        opts.sumsPath = next;
        break;
      case "--out":
        opts.outDir = next;
        break;
      case "--repo":
        opts.repo = next;
        break;
      case "--bins-dir":
        opts.binsDir = next;
        break;
      default:
        throw new Error(`Unknown option: ${flag}`);
    }
    i += 1;
  }
  if (!opts.version || !opts.tag || !opts.sumsPath || !opts.outDir) {
    throw new Error(
      "Usage: render-manifests.mjs --version <X.Y.Z> --tag <cli-vX.Y.Z> --sums <SHA256SUMS> --out <DIR> [--repo <owner/repo>] [--bins-dir <DIR>]"
    );
  }
  return opts;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const opts = parseCliArgs(process.argv.slice(2));
    const result = renderAll(opts);
    console.log(JSON.stringify(result, null, 2));
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
