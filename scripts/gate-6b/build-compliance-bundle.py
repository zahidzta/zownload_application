# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Audit transitive dependency licenses and build deterministic compliance-v<version> bundles."""

from __future__ import annotations

import argparse
import collections
import gzip
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile


FORBIDDEN_LICENSE_TOKENS = (
    "PROPRIETARY",
    "UNLICENSED",
    "UNKNOWN",
    "GPL-2.0-ONLY",
    "GPL-3.0-ONLY",
    "AGPL",
    "SSPL",
    "BUSL",
    "BSL-1",
    "CC-BY-NC",
    "JSON",
    "WTFPL",
)

COMPATIBLE_SPDX_ATOMS = {
    "0BSD",
    "APACHE-2.0",
    "BLUEOAK-1.0.0",
    "BSD-2-CLAUSE",
    "BSD-3-CLAUSE",
    "CC0-1.0",
    "CDLA-PERMISSIVE-2.0",
    "GPL-2.0-OR-LATER",
    "GPL-3.0-OR-LATER",
    "ISC",
    "LGPL-2.1-OR-LATER",
    "LGPL-3.0-OR-LATER",
    "LLVM-EXCEPTION",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "PSF-2.0",
    "UNICODE-3.0",
    "UNLICENSE",
    "ZLIB",
}


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(65536)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest().lower()


def is_gpl3_compatible_expression(expr: str) -> bool:
    clean = expr.strip()
    if not clean or clean.upper() == "MISSING":
        return False
    upper = clean.upper()
    if any(bad in upper for bad in FORBIDDEN_LICENSE_TOKENS):
        return False
    # Split OR-alternatives: an OR expression is compatible if at least one branch is compatible.
    # For single or AND-joined expressions, every atom must be recognized as compatible.
    or_branches = [b.strip() for b in re.split(r"\s+OR\s+|\s*/\s*", clean)]
    for branch in or_branches:
        atoms = [
            tok.strip("() ")
            for tok in re.split(r"\s+(?:AND|WITH)\s+", branch)
            if tok.strip("() ")
        ]
        if atoms and all(atom.upper() in COMPATIBLE_SPDX_ATOMS for atom in atoms):
            return True
    return False


def read_json_fence(markdown_path: Path, fence_name: str) -> dict:
    text = markdown_path.read_text(encoding="utf-8")
    pattern = rf"(?ms)^```json\s+{re.escape(fence_name)}\s*\r?\n(.*?)\r?\n```"
    match = re.search(pattern, text)
    require(match is not None, f"Missing ```json {fence_name} block in {markdown_path}")
    return json.loads(match.group(1))


def audit_npm_licenses(package_lock_path: Path) -> dict:
    data = json.loads(package_lock_path.read_text(encoding="utf-8"))
    packages = data.get("packages", {})
    runtime_counts: collections.Counter[str] = collections.Counter()
    dev_counts: collections.Counter[str] = collections.Counter()
    unresolved: list[dict] = []

    for pkg_path, meta in sorted(packages.items()):
        if not pkg_path:
            continue
        lic = str(meta.get("license") or "").strip()
        is_dev = bool(meta.get("dev"))
        if not lic or not is_gpl3_compatible_expression(lic):
            unresolved.append({"package": pkg_path, "license": lic or "MISSING", "dev": is_dev})
        if is_dev:
            dev_counts[lic or "MISSING"] += 1
        else:
            runtime_counts[lic or "MISSING"] += 1

    return {
        "totalPackages": sum(runtime_counts.values()) + sum(dev_counts.values()),
        "runtimePackages": sum(runtime_counts.values()),
        "devPackages": sum(dev_counts.values()),
        "runtimeLicenses": dict(sorted(runtime_counts.items())),
        "devLicenses": dict(sorted(dev_counts.items())),
        "unresolved": unresolved,
    }


def load_cargo_metadata(manifest_path: Path) -> dict:
    for extra in (["--offline"], []):
        proc = subprocess.run(
            ["cargo", "metadata", "--manifest-path", str(manifest_path), "--format-version", "1", *extra],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=False,
        )
        if proc.returncode == 0:
            return json.loads(proc.stdout)
    raise ValueError(f"cargo metadata failed for {manifest_path}: {proc.stderr[-400:]}")


def audit_cargo_licenses(manifest_path: Path, metadata_override: Path | None = None) -> dict:
    meta = (
        json.loads(metadata_override.read_text(encoding="utf-8"))
        if metadata_override is not None
        else load_cargo_metadata(manifest_path)
    )
    counts: collections.Counter[str] = collections.Counter()
    unresolved: list[dict] = []

    for pkg in meta.get("packages", []):
        name = f"{pkg['name']}@{pkg['version']}"
        lic = str(pkg.get("license") or "").strip()
        if not lic or not is_gpl3_compatible_expression(lic):
            unresolved.append({"package": name, "license": lic or "MISSING"})
        counts[lic or "MISSING"] += 1

    return {
        "totalPackages": sum(counts.values()),
        "licenses": dict(sorted(counts.items())),
        "unresolved": unresolved,
    }


def audit_android_licenses(
    android_inventory_path: Path,
    build_gradle_path: Path,
    tauri_settings_path: Path,
) -> dict:
    inv = json.loads(android_inventory_path.read_text(encoding="utf-8"))
    gradle_text = build_gradle_path.read_text(encoding="utf-8")
    settings_text = tauri_settings_path.read_text(encoding="utf-8")

    declared_impl = re.findall(r'implementation\("([^"]+)"\)', gradle_text)
    declared_modules = re.findall(r'include\(":([^"]+)"\)', settings_text)

    maven_artifacts = inv.get("mavenArtifacts", [])
    project_modules = inv.get("projectModules", [])
    coord_map = {item["coordinate"]: item for item in maven_artifacts}
    module_map = {item["name"]: item for item in project_modules}
    unresolved: list[dict] = []

    for coord in declared_impl:
        g, a, _v = coord.split(":")
        if not any(c.startswith(f"{g}:{a}:") for c in coord_map):
            unresolved.append({"package": coord, "license": "MISSING_FROM_INVENTORY"})

    for mod in declared_modules:
        mod_name = f":{mod}"
        if mod_name not in module_map:
            unresolved.append({"package": mod_name, "license": "MISSING_MODULE"})

    counts: collections.Counter[str] = collections.Counter()
    for item in maven_artifacts:
        spdx = str(item.get("spdx") or "").strip()
        if not spdx or not is_gpl3_compatible_expression(spdx):
            unresolved.append({"package": item.get("coordinate", "unknown"), "license": spdx or "MISSING"})
        counts[spdx or "MISSING"] += 1
    for item in project_modules:
        spdx = str(item.get("spdx") or "").strip()
        if not spdx or not is_gpl3_compatible_expression(spdx):
            unresolved.append({"package": item.get("name", "unknown"), "license": spdx or "MISSING"})
        counts[spdx or "MISSING"] += 1

    return {
        "configuration": inv.get("configuration"),
        "mavenArtifactCount": len(maven_artifacts),
        "projectModuleCount": len(project_modules),
        "declaredImplementationDeps": declared_impl,
        "licenses": dict(sorted(counts.items())),
        "unresolved": unresolved,
    }


def run_license_audit(repo_root: Path, cargo_metadata_json: Path | None = None) -> dict:
    npm = audit_npm_licenses(repo_root / "package-lock.json")
    cargo = audit_cargo_licenses(repo_root / "src-tauri/Cargo.toml", metadata_override=cargo_metadata_json)
    android = audit_android_licenses(
        repo_root / "docs/gates/evidence/6b/android-runtime-licenses.json",
        repo_root / "src-tauri/gen/android/app/build.gradle.kts",
        repo_root / "src-tauri/gen/android/tauri.settings.gradle",
    )
    unresolved_count = len(npm["unresolved"]) + len(cargo["unresolved"]) + len(android["unresolved"])
    report = {
        "schema": 1,
        "projectLicense": "GPL-3.0-or-later",
        "unresolvedCount": unresolved_count,
        "npm": npm,
        "cargo": cargo,
        "android": android,
    }
    require(
        unresolved_count == 0,
        f"Unresolved or incompatible transitive licenses detected ({unresolved_count}): "
        f"npm={npm['unresolved']} cargo={cargo['unresolved']} android={android['unresolved']}",
    )
    return report


def write_deterministic_targz(dest: Path, entries: list[tuple[str, bytes]]) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    with dest.open("wb") as raw_out:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_out, mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as tf:
                for arcname, payload in sorted(entries, key=lambda item: item[0]):
                    info = tarfile.TarInfo(name=arcname)
                    info.size = len(payload)
                    info.mtime = 0
                    info.uid = 0
                    info.gid = 0
                    info.uname = ""
                    info.gname = ""
                    info.mode = 0o644
                    tf.addfile(info, io.BytesIO(payload))


def collect_local_source_archives(repo_root: Path, source_lock: dict, runtime_lock: dict) -> tuple[list[tuple[str, bytes]], list[dict]]:
    expected_hashes: dict[str, tuple[str, str]] = {}
    for key in ("ytDlp", "ejs", "quickjs", "ffmpeg", "lame", "zlib"):
        entry = source_lock[key]
        src = entry["source"]
        expected_hashes[src["sha256"].lower()] = (key, Path(src["url"]).name)
    expected_hashes[source_lock["ffmpeg"]["signingKey"]["sha256"].lower()] = ("ffmpeg-signing-key", "ffmpeg-devel.asc")
    expected_hashes[source_lock["ffmpeg"]["source"]["signatureSha256"].lower()] = ("ffmpeg-signature", "ffmpeg-8.1.3.tar.xz.asc")

    py = runtime_lock["python"]
    expected_hashes[py["sha256"].lower()] = ("cpython", Path(py["sourceUrl"]).name)
    for dep in runtime_lock["nativeDependencies"]:
        expected_hashes[dep["sha256"].lower()] = (dep["name"], Path(dep["sourceUrl"]).name)
    for dep in runtime_lock["pythonPackages"]:
        expected_hashes[dep["sha256"].lower()] = (dep["name"], Path(dep["sourceUrl"]).name)

    search_roots = [
        repo_root / "work/android/gate-5a/5a-03-cpython/source-inputs",
        repo_root / "work/android/gate-5a/5a-04-ffmpeg/downloads",
        repo_root / "work/engine/downloads",
    ]
    found_by_hash: dict[str, Path] = {}
    for sroot in search_roots:
        if not sroot.is_dir():
            continue
        for item in sorted(sroot.rglob("*")):
            if item.is_file():
                digest = sha256_file(item)
                if digest in expected_hashes and digest not in found_by_hash:
                    found_by_hash[digest] = item

    missing = [f"{name} ({sha[:12]})" for sha, (name, _) in sorted(expected_hashes.items()) if sha not in found_by_hash]
    require(not missing, f"Missing locked corresponding source archives locally: {missing}")

    tar_entries: list[tuple[str, bytes]] = []
    records: list[dict] = []
    for sha, (comp, archive_name) in sorted(expected_hashes.items(), key=lambda item: item[1][1]):
        path = found_by_hash[sha]
        data = path.read_bytes()
        arcname = f"corresponding-sources/{archive_name}"
        tar_entries.append((arcname, data))
        records.append({"component": comp, "archive": archive_name, "sha256": sha, "bytes": len(data)})
    return tar_entries, records


def build_compliance_bundle(
    *,
    repo_root: Path,
    version: str,
    output_dir: Path,
    include_local_sources: bool = False,
    cargo_metadata_json: Path | None = None,
) -> Path:
    engine_sources_path = repo_root / "docs/engine-sources.md"
    source_lock = read_json_fence(engine_sources_path, "source-lock")
    runtime_lock = read_json_fence(engine_sources_path, "android-python-runtime-lock")
    license_audit = run_license_audit(repo_root, cargo_metadata_json=cargo_metadata_json)

    output_dir.mkdir(parents=True, exist_ok=True)

    manifest = {
        "schema": 1,
        "version": version,
        "appTag": f"app-v{version}",
        "complianceTag": f"compliance-v{version}",
        "projectLicense": "GPL-3.0-or-later",
        "v1Targets": ["windows-x64", "linux-x64", "android-arm64-v8a"],
        "deferredTargets": ["macos (deferred post-v1 by owner on 2026-11-29)"],
        "desktopLgplFfmpeg": {
            "version": source_lock["ffmpeg"]["version"],
            "license": "LGPL-2.1-or-later",
            "gplEnabled": False,
            "nonfreeEnabled": False,
            "relinkingRequired": True,
            "recipeDocument": "docs/engine-builds.md",
        },
        "androidGplFfmpeg": {
            "version": source_lock["ffmpeg"]["version"],
            "license": "GPL-2.0-or-later",
            "gplEnabled": True,
            "nonfreeEnabled": False,
            "x264OrX265Enabled": False,
        },
        "lockedEngineSources": {
            "ytDlp": {"version": source_lock["ytDlp"]["version"], "sha256": source_lock["ytDlp"]["source"]["sha256"]},
            "ejs": {"version": source_lock["ejs"]["version"], "sha256": source_lock["ejs"]["source"]["sha256"]},
            "quickjs": {"version": source_lock["quickjs"]["version"], "sha256": source_lock["quickjs"]["source"]["sha256"]},
            "ffmpeg": {"version": source_lock["ffmpeg"]["version"], "sha256": source_lock["ffmpeg"]["source"]["sha256"]},
            "lame": {"version": source_lock["lame"]["version"], "sha256": source_lock["lame"]["source"]["sha256"]},
            "zlib": {"version": source_lock["zlib"]["version"], "sha256": source_lock["zlib"]["source"]["sha256"]},
            "cpython": {"version": runtime_lock["python"]["version"], "sha256": runtime_lock["python"]["sha256"]},
        },
        "windowsRuntimeEntitlement": {
            "embeddedDlls": ["VCRUNTIME140.dll", "ucrtbase.dll", "api-ms-win-*"],
            "sourceComponent": "Official yt-dlp 2026.08.19 (yt-dlp_win.zip)",
            "publicReleaseGate": "Owner legal review and Microsoft VC++/UCRT redistribution entitlement verification required before public v1.0.0",
        },
        "transitiveLicenseAudit": {
            "unresolvedCount": license_audit["unresolvedCount"],
            "npmTotal": license_audit["npm"]["totalPackages"],
            "cargoTotal": license_audit["cargo"]["totalPackages"],
            "androidMavenTotal": license_audit["android"]["mavenArtifactCount"],
            "androidModuleTotal": license_audit["android"]["projectModuleCount"],
        },
    }

    manifest_name = f"zownload-{version}-compliance-manifest.json"
    manifest_bytes = (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("utf-8")
    (output_dir / manifest_name).write_bytes(manifest_bytes)

    audit_bytes = (json.dumps(license_audit, indent=2, sort_keys=True) + "\n").encode("utf-8")

    bundled_repo_files = [
        "LICENSE",
        "README.md",
        "docs/THIRD-PARTY-NOTICES.md",
        "docs/engine-sources.md",
        "docs/engine-builds.md",
        "docs/toolchain.md",
        "docs/gates/evidence/5a/5a-06-apk-engine-manifest.json",
        "docs/gates/evidence/6b/android-runtime-licenses.json",
        "package.json",
        "package-lock.json",
        "src-tauri/Cargo.toml",
        "src-tauri/Cargo.lock",
        "src-tauri/gen/android/app/build.gradle.kts",
    ]
    tar_entries: list[tuple[str, bytes]] = [
        (f"zownload-{version}-notices/{manifest_name}", manifest_bytes),
        (f"zownload-{version}-notices/transitive-licenses.json", audit_bytes),
    ]
    legal_dossier = repo_root / "docs/gates/evidence/6b/6b-04-legal-compliance.md"
    if legal_dossier.is_file():
        bundled_repo_files.append("docs/gates/evidence/6b/6b-04-legal-compliance.md")

    for rel in bundled_repo_files:
        src_file = repo_root / rel
        require(src_file.is_file(), f"Missing compliance bundle input file: {rel}")
        # Normalize CRLF->LF only for deterministic cross-OS packaging of text docs/manifests
        raw = src_file.read_bytes().replace(b"\r\n", b"\n")
        tar_entries.append((f"zownload-{version}-notices/{rel}", raw))

    notices_tar_name = f"zownload-{version}-notices-and-recipes.tar.gz"
    write_deterministic_targz(output_dir / notices_tar_name, tar_entries)

    generated_files = [manifest_name, notices_tar_name]

    if include_local_sources:
        src_entries, src_records = collect_local_source_archives(repo_root, source_lock, runtime_lock)
        src_manifest_bytes = (json.dumps(src_records, indent=2, sort_keys=True) + "\n").encode("utf-8")
        src_entries.append(("corresponding-sources/source-archives.json", src_manifest_bytes))
        sources_tar_name = f"zownload-{version}-corresponding-sources.tar.gz"
        write_deterministic_targz(output_dir / sources_tar_name, src_entries)
        generated_files.append(sources_tar_name)

    sums_lines = [f"{sha256_file(output_dir / fname)}  {fname}\n" for fname in sorted(generated_files)]
    sums_path = output_dir / "SHA256SUMS.txt"
    sums_path.write_bytes("".join(sums_lines).encode("utf-8"))
    return sums_path


def verify_compliance_dir(target_dir: Path) -> None:
    require(target_dir.is_dir(), f"Compliance directory not found: {target_dir}")
    sums_path = target_dir / "SHA256SUMS.txt"
    require(sums_path.is_file(), f"Missing SHA256SUMS.txt in {target_dir}")

    lines = [line for line in sums_path.read_text(encoding="utf-8").splitlines() if line.strip()]
    require(len(lines) >= 2, "SHA256SUMS.txt must list at least the manifest and notices archive")

    recorded: dict[str, str] = {}
    for line in lines:
        match = re.fullmatch(r"([0-9a-f]{64})  ([^\s/\\]+)", line)
        require(match is not None, f"Malformed SHA256SUMS.txt line: {line!r}")
        digest, fname = match.groups()
        require(fname not in recorded, f"Duplicate SHA256SUMS.txt entry: {fname}")
        recorded[fname] = digest

    actual_files = {p.name for p in target_dir.iterdir() if p.is_file() and p.name != "SHA256SUMS.txt"}
    require(actual_files == set(recorded), f"Compliance dir file mismatch: actual={sorted(actual_files)} vs sums={sorted(recorded)}")

    for fname, expected_sha in sorted(recorded.items()):
        actual_sha = sha256_file(target_dir / fname)
        require(actual_sha == expected_sha, f"SHA-256 mismatch for {fname}: expected={expected_sha}, actual={actual_sha}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Zownload compliance bundle builder and license auditor.")
    sub = parser.add_subparsers(dest="command", required=True)

    p_audit = sub.add_parser("audit-licenses")
    p_audit.add_argument("--repo-root", type=Path, default=Path("."))
    p_audit.add_argument("--cargo-metadata-json", type=Path, default=None)
    p_audit.add_argument("--json-out", type=Path, default=None)

    p_build = sub.add_parser("build")
    p_build.add_argument("--repo-root", type=Path, default=Path("."))
    p_build.add_argument("--version", required=True)
    p_build.add_argument("--output-dir", required=True, type=Path)
    p_build.add_argument("--include-local-sources", action="store_true")
    p_build.add_argument("--cargo-metadata-json", type=Path, default=None)

    p_verify = sub.add_parser("verify")
    p_verify.add_argument("--dir", required=True, type=Path)

    args = parser.parse_args()
    try:
        if args.command == "audit-licenses":
            report = run_license_audit(args.repo_root.resolve(), cargo_metadata_json=args.cargo_metadata_json)
            if args.json_out:
                args.json_out.parent.mkdir(parents=True, exist_ok=True)
                args.json_out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
            print(
                f"PASS: License audit complete (unresolved=0; npm={report['npm']['totalPackages']}, "
                f"cargo={report['cargo']['totalPackages']}, androidMaven={report['android']['mavenArtifactCount']}, "
                f"androidModules={report['android']['projectModuleCount']})."
            )
        elif args.command == "build":
            sums = build_compliance_bundle(
                repo_root=args.repo_root.resolve(),
                version=args.version,
                output_dir=args.output_dir.resolve(),
                include_local_sources=args.include_local_sources,
                cargo_metadata_json=args.cargo_metadata_json,
            )
            print(f"PASS: Built compliance bundle and checksums at {sums}")
        elif args.command == "verify":
            verify_compliance_dir(args.dir.resolve())
            print(f"PASS: Verified compliance bundle SHA256SUMS.txt in {args.dir}")
    except (ValueError, json.JSONDecodeError) as err:
        print(f"ERROR: {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
