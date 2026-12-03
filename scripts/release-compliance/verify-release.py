# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Unified v1 10-asset release verifier across Windows x64, Linux x64, and Android arm64-v8a."""

from __future__ import annotations

import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile


REPOSITORY = "zahidzta/zownload_application"
WINDOWS_KEYS = {"windows-x86_64", "windows-x86_64-msi", "windows-x86_64-nsis"}
V1_UPDATER_KEYS = WINDOWS_KEYS | {"linux-x86_64"}
DEFAULT_TAURI_CONF = Path("src-tauri/tauri.conf.json")
DEFAULT_RELEASE_CONFIG = Path("scripts/android-release/release-config.json")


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


def desktop_installers(version: str) -> dict[str, str]:
    return {
        "windows-nsis": f"Zownload_{version}_x64-setup.exe",
        "windows-msi": f"Zownload_{version}_x64_en-US.msi",
        "linux-appimage": f"Zownload_{version}_amd64.AppImage",
        "linux-deb": f"Zownload_{version}_amd64.deb",
    }


def android_asset_name(version: str) -> str:
    return f"Zownload_{version}_arm64-v8a.apk"


def v1_expected_assets(version: str) -> set[str]:
    names: set[str] = {"latest.json", android_asset_name(version)}
    for installer in desktop_installers(version).values():
        names.add(installer)
        names.add(f"{installer}.sig")
    return names


def classify_forbidden_asset(name: str) -> str:
    lower = name.lower()
    if lower.endswith((".dmg", ".app.tar.gz", ".app.tar.gz.sig")) or "darwin" in lower:
        return "macOS asset (deferred post-v1)"
    if lower.endswith(".aab"):
        return "disallowed Android App Bundle (.aab)"
    if "sha256sums" in lower or "compliance" in lower or "corresponding-source" in lower or "notices-and-recipes" in lower:
        return "compliance/source artifact (belongs in dedicated compliance-v<version> release)"
    if lower.endswith((".rpm", ".flatpak", ".snap", ".msix", ".appx")):
        return "unsupported installer format outside Section 8.6"
    if any(abi in lower for abi in ("armeabi-v7a", "x86_64.apk", "x86.apk", "universal.apk")):
        return "disallowed Android ABI/APK variant"
    return "unexpected non-allowlisted asset"


def verify_release_metadata(release: dict, version: str, expected_state: str) -> dict[str, dict]:
    require(release.get("tag_name") == f"app-v{version}", f"Release tag_name {release.get('tag_name')!r} != 'app-v{version}'")

    is_draft = bool(release.get("draft"))
    is_prerelease = bool(release.get("prerelease"))
    if expected_state == "draft":
        require(is_draft is True, "Expected GitHub Release state 'draft' (draft=True)")
    elif expected_state == "prerelease":
        require(is_draft is False and is_prerelease is True, "Expected GitHub Release state 'prerelease' (draft=False, prerelease=True)")
    elif expected_state == "published":
        require(is_draft is False and is_prerelease is False, "Expected GitHub Release state 'published' (draft=False, prerelease=False)")
    else:
        raise ValueError(f"Unsupported expected_state: {expected_state!r}")

    assets = release.get("assets", [])
    asset_map: dict[str, dict] = {}
    for asset in assets:
        name = asset["name"]
        require(name not in asset_map, f"Duplicate release asset name: {name}")
        asset_map[name] = asset

    expected = v1_expected_assets(version)
    actual = set(asset_map)
    missing = sorted(expected - actual)
    extra = sorted(actual - expected)
    if missing or extra:
        details: list[str] = []
        if missing:
            details.append(f"missing={missing}")
        if extra:
            tagged = [f"{name} [{classify_forbidden_asset(name)}]" for name in extra]
            details.append(f"extra={tagged}")
        raise ValueError(f"v1 10-asset allowlist mismatch ({'; '.join(details)})")
    return asset_map


def _asset_target_for_url(url: str, release: dict, version: str) -> str:
    api_match = re.fullmatch(rf"https://api\.github\.com/repos/{REPOSITORY}/releases/assets/(\d+)", url)
    if api_match:
        matches = [asset for asset in release["assets"] if str(asset["id"]) == api_match[1]]
        require(len(matches) == 1, f"Updater asset ID absent from release: {api_match[1]}")
        return matches[0]["name"]

    dl_prefix = f"https://github.com/{REPOSITORY}/releases/download/"
    if url.startswith(dl_prefix):
        parts = url[len(dl_prefix):].split("/")
        require(len(parts) == 2 and parts[0] == f"app-v{version}", f"Updater download URL targets unexpected tag/path: {url}")
        return parts[1]

    raise ValueError(f"Unexpected updater URL format: {url}")


def verify_latest_json(latest: dict, release: dict, version: str, assets_dir: Path) -> None:
    require(latest.get("version") == version, f"latest.json version {latest.get('version')!r} != {version!r}")
    platforms = latest.get("platforms")
    require(isinstance(platforms, dict), "latest.json platforms must be an object")

    darwin_keys = sorted(k for k in platforms if "darwin" in k.lower() or "macos" in k.lower())
    require(not darwin_keys, f"latest.json contains macOS updater targets (deferred post-v1): {darwin_keys}")
    require(set(platforms) == V1_UPDATER_KEYS, f"latest.json platform keys mismatch: expected {sorted(V1_UPDATER_KEYS)}, got {sorted(platforms)}")

    expected_targets = {
        "windows-x86_64": f"Zownload_{version}_x64_en-US.msi",
        "windows-x86_64-msi": f"Zownload_{version}_x64_en-US.msi",
        "windows-x86_64-nsis": f"Zownload_{version}_x64-setup.exe",
        "linux-x86_64": f"Zownload_{version}_amd64.AppImage",
    }
    for key, expected_pkg in expected_targets.items():
        entry = platforms[key]
        require(isinstance(entry, dict), f"latest.json platform {key} must be an object")
        actual_pkg = _asset_target_for_url(str(entry.get("url", "")), release, version)
        require(actual_pkg == expected_pkg, f"latest.json {key} targets {actual_pkg!r}, expected {expected_pkg!r}")
        sig_text = (assets_dir / f"{expected_pkg}.sig").read_text(encoding="utf-8").strip()
        require(str(entry.get("signature", "")).strip() == sig_text, f"latest.json {key} signature differs from {expected_pkg}.sig")

    deb_name = f"Zownload_{version}_amd64.deb"
    deb_asset = next(a for a in release["assets"] if a["name"] == deb_name)
    deb_url = deb_asset.get("browser_download_url", "")
    if deb_url:
        dl_prefix = f"https://github.com/{REPOSITORY}/releases/download/"
        require(deb_url.startswith(dl_prefix), f"Unexpected .deb browser_download_url: {deb_url}")
        parts = deb_url[len(dl_prefix):].split("/")
        require(
            len(parts) == 2 and parts[1] == deb_name and (parts[0] == f"app-v{version}" or re.fullmatch(r"untagged-[0-9a-f]+", parts[0])),
            f"Direct .deb download URL targets wrong tag or asset: {deb_url}",
        )


def _tool_cmd(tool: str) -> list[str]:
    if tool.lower().endswith(".py"):
        return [sys.executable, tool]
    return [tool]


def verify_minisign_signatures(assets_dir: Path, version: str, pubkey_b64: str, minisign_bin: str) -> None:
    public_key = base64.b64decode(pubkey_b64, validate=True)
    with tempfile.TemporaryDirectory(prefix="zownload-v1-minisign-") as tmp:
        work = Path(tmp)
        pub_path = work / "updater.pub"
        pub_path.write_bytes(public_key)
        base_cmd = _tool_cmd(minisign_bin)

        for label, filename in desktop_installers(version).items():
            pkg_path = assets_dir / filename
            sig_path = assets_dir / f"{filename}.sig"
            require(pkg_path.is_file(), f"Missing desktop installer for Minisign check: {pkg_path}")
            require(sig_path.is_file(), f"Missing desktop signature for Minisign check: {sig_path}")

            sig_bytes = base64.b64decode(sig_path.read_text(encoding="utf-8").strip(), validate=True)
            decoded_sig = work / f"{label}.minisig"
            decoded_sig.write_bytes(sig_bytes)

            good = subprocess.run(
                [*base_cmd, "-V", "-p", str(pub_path), "-m", str(pkg_path), "-x", str(decoded_sig)],
                capture_output=True,
                text=True,
                check=False,
            )
            require(good.returncode == 0, f"{filename} Minisign verification failed: {good.stderr or good.stdout}")

            tampered = work / filename
            shutil.copyfile(pkg_path, tampered)
            with tampered.open("ab") as out:
                out.write(b"\x00")
            bad = subprocess.run(
                [*base_cmd, "-V", "-p", str(pub_path), "-m", str(tampered), "-x", str(decoded_sig)],
                capture_output=True,
                text=True,
                check=False,
            )
            require(bad.returncode != 0, f"{filename} Minisign signature accepted a 1-byte tampered file")
            tampered.unlink()


def verify_android_apk_asset(
    apk_path: Path,
    version: str,
    cert_sha256: str,
    apksigner_bin: str | None = None,
    manifest_path: Path | None = None,
) -> None:
    require(apk_path.is_file(), f"Missing Android APK: {apk_path}")
    expected_name = android_asset_name(version)
    require(apk_path.name == expected_name, f"APK filename {apk_path.name!r} != {expected_name!r}")

    if apksigner_bin:
        proc = subprocess.run(
            [*_tool_cmd(apksigner_bin), "verify", "--verbose", "--print-certs", str(apk_path)],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=False,
        )
        output = f"{proc.stdout}\n{proc.stderr}"
        require(proc.returncode == 0, f"apksigner verify failed ({proc.returncode}): {output}")
        match = re.search(r"Signer #1 certificate SHA-256 digest:\s*([0-9a-fA-F]{64})", output)
        require(match is not None, f"Signer #1 SHA-256 missing in apksigner output: {output}")
        actual_cert = match.group(1).lower()
        require(actual_cert == cert_sha256.lower(), f"APK signer cert SHA-256 {actual_cert} != pinned {cert_sha256.lower()}")

    with zipfile.ZipFile(apk_path, "r") as apk_zip:
        names = [info.filename for info in apk_zip.infolist() if not info.is_dir()]
        name_set = set(names)
        require(len(names) == len(name_set), "APK contains duplicate ZIP entry paths")

        lib_entries = [name for name in names if name.startswith("lib/")]
        require(len(lib_entries) > 0, "APK contains no native libraries under lib/")
        bad_libs = [name for name in lib_entries if not name.startswith("lib/arm64-v8a/")]
        require(not bad_libs, f"APK contains non-arm64-v8a native libraries: {bad_libs}")

        legacy_entries = [name for name in names if re.search(r"youtubedl|0\.18\.1|libpython\.zip\.so", name)]
        require(not legacy_entries, f"APK contains legacy 0.18.1 entries: {legacy_entries}")

        if manifest_path is not None:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8-sig"))
            archive_info = manifest["assetArchive"]
            archive_path = archive_info["apkPath"]
            require(archive_path in name_set, f"APK is missing {archive_path}")
            archive_bytes = apk_zip.read(archive_path)
            require(len(archive_bytes) == archive_info["bytes"], f"{archive_path} length mismatch")
            require(sha256_bytes(archive_bytes) == archive_info["sha256"], f"{archive_path} SHA-256 mismatch")

            with zipfile.ZipFile(io.BytesIO(archive_bytes), "r") as runtime_zip:
                runtime_names = {info.filename for info in runtime_zip.infolist() if not info.is_dir()}
                require(len(runtime_names) == archive_info["entryCount"], f"{archive_path} entry count mismatch")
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


def verify_uploaded_hashes(asset_map: dict[str, dict], assets_dir: Path) -> None:
    for name, asset in asset_map.items():
        local_file = assets_dir / name
        require(local_file.is_file(), f"Missing downloaded/staged asset file: {local_file}")
        if "size" in asset:
            require(asset["size"] == local_file.stat().st_size, f"Size mismatch for {name}: remote={asset['size']} local={local_file.stat().st_size}")
        digest = asset.get("digest")
        if isinstance(digest, str) and digest.startswith("sha256:"):
            actual_digest = f"sha256:{sha256_file(local_file)}"
            require(digest.lower() == actual_digest, f"SHA-256 mismatch for {name}: remote={digest} local={actual_digest}")


def verify_release_bundle(
    *,
    release: dict,
    version: str,
    expected_state: str,
    assets_dir: Path,
    pubkey_b64: str,
    cert_sha256: str,
    minisign_bin: str | None = None,
    apksigner_bin: str | None = None,
    android_manifest: Path | None = None,
) -> None:
    asset_map = verify_release_metadata(release, version, expected_state)
    verify_uploaded_hashes(asset_map, assets_dir)

    latest_path = assets_dir / "latest.json"
    require(latest_path.is_file(), f"Missing latest.json in {assets_dir}")
    latest = json.loads(latest_path.read_text(encoding="utf-8-sig"))
    verify_latest_json(latest, release, version, assets_dir)

    if minisign_bin:
        verify_minisign_signatures(assets_dir, version, pubkey_b64, minisign_bin)

    verify_android_apk_asset(
        assets_dir / android_asset_name(version),
        version,
        cert_sha256,
        apksigner_bin=apksigner_bin,
        manifest_path=android_manifest,
    )


def _load_config(tauri_conf_path: Path, release_config_path: Path) -> tuple[str, str]:
    tauri_conf = json.loads(tauri_conf_path.read_text(encoding="utf-8-sig"))
    release_cfg = json.loads(release_config_path.read_text(encoding="utf-8-sig"))
    pubkey = str(tauri_conf["plugins"]["updater"]["pubkey"])
    cert_sha256 = str(release_cfg["signing"]["certSha256"])
    return pubkey, cert_sha256


def _run_gh(gh_path: str, args: list[str]) -> str:
    proc = subprocess.run([gh_path, *args], capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
    require(proc.returncode == 0, f"gh {' '.join(args)} failed ({proc.returncode}): {proc.stderr or proc.stdout}")
    return proc.stdout


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify v1 10-asset release bundle.")
    sub = parser.add_subparsers(dest="command", required=True)

    for sub_name in ("verify-local", "verify-github"):
        p = sub.add_parser(sub_name)
        p.add_argument("--version", required=True)
        p.add_argument("--expected-state", required=True, choices=("draft", "prerelease", "published"))
        p.add_argument("--tauri-conf", type=Path, default=DEFAULT_TAURI_CONF)
        p.add_argument("--release-config", type=Path, default=DEFAULT_RELEASE_CONFIG)
        p.add_argument("--minisign", default=None)
        p.add_argument("--apksigner", default=None)
        p.add_argument("--android-manifest", type=Path, default=None)
        if sub_name == "verify-local":
            p.add_argument("--release-json", required=True, type=Path)
            p.add_argument("--assets-dir", required=True, type=Path)
        else:
            p.add_argument("--tag", required=True)
            p.add_argument("--draft-release-id", default=None)
            p.add_argument("--gh-path", default="gh")
            p.add_argument("--download-dir", type=Path, default=None)

    args = parser.parse_args()
    try:
        pubkey_b64, cert_sha256 = _load_config(args.tauri_conf, args.release_config)
        if args.command == "verify-local":
            release = json.loads(args.release_json.read_text(encoding="utf-8-sig"))
            verify_release_bundle(
                release=release,
                version=args.version,
                expected_state=args.expected_state,
                assets_dir=args.assets_dir,
                pubkey_b64=pubkey_b64,
                cert_sha256=cert_sha256,
                minisign_bin=args.minisign,
                apksigner_bin=args.apksigner,
                android_manifest=args.android_manifest,
            )
        else:
            api_path = (
                f"repos/{REPOSITORY}/releases/{args.draft_release_id}"
                if args.draft_release_id
                else f"repos/{REPOSITORY}/releases/tags/{args.tag}"
            )
            release = json.loads(_run_gh(args.gh_path, ["api", api_path]))
            target_tag_or_id = args.tag
            with tempfile.TemporaryDirectory(prefix="zownload-gh-release-") as tmp:
                dl_dir = args.download_dir or Path(tmp)
                dl_dir.mkdir(parents=True, exist_ok=True)
                _run_gh(args.gh_path, ["release", "download", target_tag_or_id, "--repo", REPOSITORY, "--dir", str(dl_dir), "--clobber"])
                verify_release_bundle(
                    release=release,
                    version=args.version,
                    expected_state=args.expected_state,
                    assets_dir=dl_dir,
                    pubkey_b64=pubkey_b64,
                    cert_sha256=cert_sha256,
                    minisign_bin=args.minisign,
                    apksigner_bin=args.apksigner,
                    android_manifest=args.android_manifest,
                )
    except (ValueError, json.JSONDecodeError) as err:
        print(f"ERROR: {err}", file=sys.stderr)
        return 1
    print(f"PASS: Verified 10/10 v1 release assets for app-v{args.version} ({args.expected_state}).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
