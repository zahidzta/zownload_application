# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Verify Android release APK allowlist, signing certificate, and 5A-06 payload provenance."""

from __future__ import annotations

import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import zipfile


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest().lower()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(65536)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest().lower()


def desktop_asset_names(version: str) -> set[str]:
    return {
        f"Zownload_{version}_x64-setup.exe",
        f"Zownload_{version}_x64-setup.exe.sig",
        f"Zownload_{version}_x64_en-US.msi",
        f"Zownload_{version}_x64_en-US.msi.sig",
        f"Zownload_{version}_amd64.AppImage",
        f"Zownload_{version}_amd64.AppImage.sig",
        f"Zownload_{version}_amd64.deb",
        f"Zownload_{version}_amd64.deb.sig",
        f"Zownload_{version}_aarch64.dmg",
        f"Zownload_{version}_aarch64.app.tar.gz",
        f"Zownload_{version}_aarch64.app.tar.gz.sig",
        f"Zownload_{version}_x86_64.dmg",
        f"Zownload_{version}_x86_64.app.tar.gz",
        f"Zownload_{version}_x86_64.app.tar.gz.sig",
        "latest.json",
    }


def android_asset_name(version: str) -> str:
    return f"Zownload_{version}_arm64-v8a.apk"


def verify_stage(stage_dir: Path, version: str) -> Path:
    require(stage_dir.is_dir(), f"Android staging directory does not exist: {stage_dir}")
    files = sorted(item.name for item in stage_dir.iterdir() if item.is_file())
    expected = android_asset_name(version)
    require(files == [expected], f"Android staging allowlist mismatch: expected [{expected}], found {files}")
    return stage_dir / expected


def verify_apk(
    apk_path: Path,
    version: str,
    cert_sha256: str,
    manifest_path: Path,
    apksigner: str | None = None,
) -> None:
    require(apk_path.is_file(), f"APK not found: {apk_path}")
    expected_name = android_asset_name(version)
    require(apk_path.name == expected_name, f"APK filename {apk_path.name!r} must be {expected_name!r}")

    if apksigner:
        proc = subprocess.run(
            [apksigner, "verify", "--verbose", "--print-certs", str(apk_path)],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        output = f"{proc.stdout}\n{proc.stderr}"
        require(proc.returncode == 0, f"apksigner verify failed ({proc.returncode}):\n{output}")
        m = re.search(r"Signer #1 certificate SHA-256 digest:\s*([0-9a-fA-F]{64})", output)
        require(m is not None, f"Could not parse signer certificate SHA-256 from apksigner output:\n{output}")
        actual_cert = m.group(1).lower()
        require(
            actual_cert == cert_sha256.lower(),
            f"Signing certificate SHA-256 {actual_cert} does not match pinned {cert_sha256.lower()}",
        )

    manifest = json.loads(manifest_path.read_text(encoding="utf-8-sig"))
    with zipfile.ZipFile(apk_path, "r") as apk_zip:
        names = [info.filename for info in apk_zip.infolist() if not info.is_dir()]
        name_set = set(names)
        require(len(names) == len(name_set), "APK contains duplicate ZIP entry paths")

        lib_entries = [name for name in names if name.startswith("lib/")]
        require(len(lib_entries) > 0, "APK contains no native libraries under lib/")
        bad_libs = [name for name in lib_entries if not name.startswith("lib/arm64-v8a/")]
        require(not bad_libs, f"APK contains disallowed non-arm64-v8a libraries: {bad_libs}")

        legacy_entries = [name for name in names if re.search(r"youtubedl|0\.18\.1|libpython\.zip\.so", name)]
        require(not legacy_entries, f"APK contains legacy 0.18.1 artifacts: {legacy_entries}")

        archive_info = manifest["assetArchive"]
        archive_path = archive_info["apkPath"]
        require(archive_path in name_set, f"APK is missing {archive_path}")
        archive_bytes = apk_zip.read(archive_path)
        require(len(archive_bytes) == archive_info["bytes"], f"{archive_path} length mismatch")
        require(sha256_bytes(archive_bytes) == archive_info["sha256"], f"{archive_path} SHA-256 mismatch")

        with zipfile.ZipFile(io.BytesIO(archive_bytes), "r") as runtime_zip:
            runtime_names = {info.filename for info in runtime_zip.infolist() if not info.is_dir()}
            require(
                len(runtime_names) == archive_info["entryCount"],
                f"{archive_path} entry count mismatch",
            )
            for item in manifest["stagedFiles"]:
                member = item.get("archivePath")
                if member:
                    require(member in runtime_names, f"Missing runtime archive member: {member}")
                    payload = runtime_zip.read(member)
                else:
                    apk_entry = item["apkPath"]
                    require(apk_entry in name_set, f"Missing APK native payload: {apk_entry}")
                    payload = apk_zip.read(apk_entry)
                require(len(payload) == item["bytes"], f"Byte length mismatch for {item['apkPath']}")
                require(sha256_bytes(payload) == item["sha256"], f"SHA-256 mismatch for {item['apkPath']}")


def verify_release_allowlist(
    release_path: Path,
    version: str,
    latest_before: Path,
    latest_after: Path,
) -> None:
    release = json.loads(release_path.read_text(encoding="utf-8-sig"))
    require(release.get("tag_name") == f"app-v{version}", "Release tag_name differs from app version")
    assets = release.get("assets", [])
    names = [asset["name"] for asset in assets]
    require(len(names) == len(set(names)), "Release contains duplicate asset names")
    expected = desktop_asset_names(version) | {android_asset_name(version)}
    require(set(names) == expected, f"Release asset allowlist mismatch: {sorted(set(names) ^ expected)}")
    require(
        latest_before.read_bytes() == latest_after.read_bytes(),
        "Android release flow must not modify desktop latest.json",
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="command", required=True)

    p_stage = sub.add_parser("verify-stage")
    p_stage.add_argument("--stage-dir", required=True, type=Path)
    p_stage.add_argument("--version", required=True)

    p_apk = sub.add_parser("verify-apk")
    p_apk.add_argument("--apk", required=True, type=Path)
    p_apk.add_argument("--version", required=True)
    p_apk.add_argument("--cert-sha256", required=True)
    p_apk.add_argument("--manifest", required=True, type=Path)
    p_apk.add_argument("--apksigner", default=None)

    p_allow = sub.add_parser("verify-release-allowlist")
    p_allow.add_argument("--release", required=True, type=Path)
    p_allow.add_argument("--version", required=True)
    p_allow.add_argument("--latest-before", required=True, type=Path)
    p_allow.add_argument("--latest-after", required=True, type=Path)

    args = parser.parse_args()
    try:
        if args.command == "verify-stage":
            verify_stage(args.stage_dir, args.version)
        elif args.command == "verify-apk":
            verify_apk(args.apk, args.version, args.cert_sha256, args.manifest, args.apksigner)
        elif args.command == "verify-release-allowlist":
            verify_release_allowlist(args.release, args.version, args.latest_before, args.latest_after)
    except ValueError as err:
        print(f"ERROR: {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
