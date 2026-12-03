# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Unit and local artifact tests for Gate 5C Android release allowlist and provenance."""

from __future__ import annotations

import argparse
import hashlib
import io
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
import zipfile

from importlib.util import module_from_spec, spec_from_file_location  # noqa: E402


def load_release_android():
    path = Path(__file__).resolve().with_name("release-android.py")
    spec = spec_from_file_location("release_android", path)
    assert spec and spec.loader
    mod = module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


ra = load_release_android()


def build_synthetic_manifest_and_apk(root: Path, version: str = "0.0.4", *, extra_abi: bool = False, corrupt_payload: bool = False) -> tuple[Path, Path]:
    runtime_buf = io.BytesIO()
    member_bytes = b"print('zownload-ejs')\n"
    with zipfile.ZipFile(runtime_buf, "w") as rz:
        rz.writestr("site-packages/yt_dlp/version.py", member_bytes)
    runtime_bytes = runtime_buf.getvalue()

    native_bytes = b"\x7fELF-zownload-arm64"
    manifest = {
        "schema": 1,
        "assetArchive": {
            "apkPath": "assets/python-runtime.zip",
            "bytes": len(runtime_bytes),
            "sha256": hashlib.sha256(runtime_bytes).hexdigest(),
            "entryCount": 1,
        },
        "stagedFiles": [
            {
                "apkPath": "lib/arm64-v8a/libqjs.so",
                "bytes": len(native_bytes),
                "sha256": hashlib.sha256(native_bytes).hexdigest(),
            },
            {
                "apkPath": "assets/python-runtime.zip",
                "archivePath": "site-packages/yt_dlp/version.py",
                "bytes": len(member_bytes),
                "sha256": hashlib.sha256(member_bytes).hexdigest(),
            },
        ],
    }
    manifest_path = root / "android-engine-manifest.json"
    manifest_path.write_text(json.dumps(manifest), encoding="utf-8")

    apk_path = root / f"Zownload_{version}_arm64-v8a.apk"
    with zipfile.ZipFile(apk_path, "w") as az:
        az.writestr("AndroidManifest.xml", b"manifest")
        az.writestr("assets/python-runtime.zip", runtime_bytes)
        az.writestr("lib/arm64-v8a/libqjs.so", b"tampered-native" if corrupt_payload else native_bytes)
        if extra_abi:
            az.writestr("lib/armeabi-v7a/libqjs.so", b"bad-abi")
    return apk_path, manifest_path


class ReleaseAndroidTests(unittest.TestCase):
    def test_stage_accepts_single_arm64_apk_and_rejects_aab_or_extra_files(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            apk = stage / "Zownload_0.0.4_arm64-v8a.apk"
            apk.write_bytes(b"apk")
            self.assertEqual(ra.verify_stage(stage, "0.0.4"), apk)

            aab = stage / "Zownload_0.0.4_arm64-v8a.aab"
            aab.write_bytes(b"aab")
            with self.assertRaises(ValueError):
                ra.verify_stage(stage, "0.0.4")
            aab.unlink()

            sig = stage / "Zownload_0.0.4_arm64-v8a.apk.sig"
            sig.write_bytes(b"sig")
            with self.assertRaises(ValueError):
                ra.verify_stage(stage, "0.0.4")

    def test_release_allowlist_preserves_desktop_assets_and_latest_json(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            version = "0.0.5"
            self.assertEqual(len(ra.desktop_asset_names(version)), 9)
            self.assertEqual(len(ra.v1_asset_names(version)), 10)
            assets = [{"name": n} for n in sorted(ra.v1_asset_names(version))]
            release_path = root / "release.json"
            release_path.write_text(json.dumps({"tag_name": f"app-v{version}", "assets": assets}), encoding="utf-8")
            latest_before = root / "latest-before.json"
            latest_after = root / "latest-after.json"
            latest_before.write_bytes(b'{"version":"0.0.5","platforms":{"linux-x86_64":{}}}\n')
            latest_after.write_bytes(latest_before.read_bytes())

            ra.verify_release_allowlist(release_path, version, latest_before, latest_after)

            latest_after.write_bytes(b'{"version":"0.0.5","platforms":{"android-aarch64":{}}}\n')
            with self.assertRaises(ValueError):
                ra.verify_release_allowlist(release_path, version, latest_before, latest_after)
            latest_after.write_bytes(latest_before.read_bytes())

            for disallowed in (
                f"Zownload_{version}_armeabi-v7a.apk",
                f"Zownload_{version}_aarch64.dmg",
                f"Zownload_{version}_x86_64.app.tar.gz",
                "SHA256SUMS.txt",
            ):
                bad_assets = assets + [{"name": disallowed}]
                release_path.write_text(json.dumps({"tag_name": f"app-v{version}", "assets": bad_assets}), encoding="utf-8")
                with self.assertRaises(ValueError):
                    ra.verify_release_allowlist(release_path, version, latest_before, latest_after)

    def test_synthetic_apk_rejects_extra_abi_and_payload_hash_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            apk, manifest = build_synthetic_manifest_and_apk(root)
            ra.verify_apk(apk, "0.0.4", "0" * 64, manifest, apksigner=None)

            bad_abi_dir = root / "bad-abi"
            bad_abi_dir.mkdir()
            bad_abi_apk, bad_abi_manifest = build_synthetic_manifest_and_apk(bad_abi_dir, extra_abi=True)
            with self.assertRaises(ValueError):
                ra.verify_apk(bad_abi_apk, "0.0.4", "0" * 64, bad_abi_manifest, apksigner=None)

            bad_hash_dir = root / "bad-hash"
            bad_hash_dir.mkdir()
            bad_hash_apk, bad_hash_manifest = build_synthetic_manifest_and_apk(bad_hash_dir, corrupt_payload=True)
            with self.assertRaises(ValueError):
                ra.verify_apk(bad_hash_apk, "0.0.4", "0" * 64, bad_hash_manifest, apksigner=None)


def verify_real_signed_apk(apk: Path, version: str, cert_sha256: str, manifest: Path, apksigner: str) -> None:
    ra.verify_apk(apk, version, cert_sha256, manifest, apksigner=apksigner)
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / "stage"
        stage.mkdir()
        staged_copy = stage / apk.name
        shutil.copy2(apk, staged_copy)
        ra.verify_stage(stage, version)

        wrong_cert = ("f" if cert_sha256[0].lower() != "f" else "0") + cert_sha256[1:]
        try:
            ra.verify_apk(staged_copy, version, wrong_cert, manifest, apksigner=apksigner)
        except ValueError:
            pass
        else:
            raise AssertionError("Expected wrong signing certificate SHA-256 to be rejected")

        # Tamper with a signed APK byte so apksigner must reject it.
        raw = bytearray(staged_copy.read_bytes())
        raw[-10] ^= 0xFF
        tampered = Path(tmp) / apk.name
        tampered.write_bytes(bytes(raw))
        try:
            ra.verify_apk(tampered, version, cert_sha256, manifest, apksigner=apksigner)
        except ValueError:
            pass
        else:
            raise AssertionError("Expected tampered signed APK to be rejected by apksigner")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--apk", type=Path, default=None)
    parser.add_argument("--version", default="0.0.4")
    parser.add_argument("--cert-sha256", default=None)
    parser.add_argument("--manifest", type=Path, default=None)
    parser.add_argument("--apksigner", default=None)
    args, remaining = parser.parse_known_args()

    suite = unittest.defaultTestLoader.loadTestsFromTestCase(ReleaseAndroidTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if not result.wasSuccessful():
        return 1

    if args.apk:
        if not (args.cert_sha256 and args.manifest and args.apksigner):
            print("ERROR: --cert-sha256, --manifest, and --apksigner are required with --apk", file=sys.stderr)
            return 1
        verify_real_signed_apk(args.apk, args.version, args.cert_sha256, args.manifest, args.apksigner)
        print(f"PASS: Real signed APK {args.apk.name} verified and tampered/wrong-cert variants rejected.")

    return 0


if __name__ == "__main__":
    sys.exit(main())
