# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Unit tests for the unified Gate 6B 10-asset v1 release verifier."""

from __future__ import annotations

import base64
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
import zipfile

from importlib.util import module_from_spec, spec_from_file_location


def load_verify_release():
    path = Path(__file__).resolve().with_name("verify-release.py")
    spec = spec_from_file_location("verify_release", path)
    assert spec and spec.loader
    mod = module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


vr = load_verify_release()

PINNED_CERT_SHA256 = "b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b"
MOCK_MINISIGN = r"""import sys, hashlib
from pathlib import Path
args = sys.argv[1:]
msg = Path(args[args.index('-m') + 1]).read_bytes()
sig = Path(args[args.index('-x') + 1]).read_bytes().decode('utf-8').strip()
expected = 'MOCKSIG:' + hashlib.sha256(msg).hexdigest()
raise SystemExit(0 if sig == expected else 1)
"""
MOCK_APKSIGNER = f"""import sys
print("Verifies")
print("Signer #1 certificate SHA-256 digest: {PINNED_CERT_SHA256}")
raise SystemExit(0)
"""


def build_mock_release(
    root: Path,
    version: str = "0.0.5",
    *,
    draft: bool = True,
    prerelease: bool = False,
    use_published_urls: bool = False,
    extra_abi_apk: bool = False,
    legacy_apk: bool = False,
) -> tuple[Path, Path, str, Path, Path]:
    assets_dir = root / "assets"
    assets_dir.mkdir(parents=True, exist_ok=True)
    pubkey_b64 = base64.b64encode(b"mock-minisign-public-key").decode("ascii")

    minisign_py = root / "mock_minisign.py"
    minisign_py.write_text(MOCK_MINISIGN, encoding="utf-8")
    apksigner_py = root / "mock_apksigner.py"
    apksigner_py.write_text(MOCK_APKSIGNER, encoding="utf-8")

    asset_records: list[dict] = []
    asset_ids: dict[str, int] = {}
    next_id = 100

    for name in sorted(vr.desktop_installers(version).values()):
        payload = f"binary-payload-for-{name}".encode("utf-8")
        (assets_dir / name).write_bytes(payload)
        sig_payload = f"MOCKSIG:{hashlib.sha256(payload).hexdigest()}".encode("utf-8")
        sig_b64 = base64.b64encode(sig_payload).decode("ascii")
        sig_bytes = (sig_b64 + "\n").encode("utf-8")
        (assets_dir / f"{name}.sig").write_bytes(sig_bytes)

        for fname, raw in ((name, payload), (f"{name}.sig", sig_bytes)):
            asset_ids[fname] = next_id
            asset_records.append(
                {
                    "id": next_id,
                    "name": fname,
                    "size": len(raw),
                    "digest": f"sha256:{hashlib.sha256(raw).hexdigest()}",
                    "browser_download_url": f"https://github.com/{vr.REPOSITORY}/releases/download/app-v{version}/{fname}",
                }
            )
            next_id += 1

    apk_name = vr.android_asset_name(version)
    apk_path = assets_dir / apk_name
    with zipfile.ZipFile(apk_path, "w") as zf:
        zf.writestr("AndroidManifest.xml", b"manifest")
        zf.writestr("lib/arm64-v8a/libqjs.so", b"\x7fELF")
        if extra_abi_apk:
            zf.writestr("lib/x86_64/libqjs.so", b"bad-abi")
        if legacy_apk:
            zf.writestr("lib/arm64-v8a/libpython.zip.so", b"legacy")
    apk_bytes = apk_path.read_bytes()
    asset_ids[apk_name] = next_id
    asset_records.append(
        {
            "id": next_id,
            "name": apk_name,
            "size": len(apk_bytes),
            "digest": f"sha256:{hashlib.sha256(apk_bytes).hexdigest()}",
            "browser_download_url": f"https://github.com/{vr.REPOSITORY}/releases/download/app-v{version}/{apk_name}",
        }
    )
    next_id += 1

    def url_for(pkg: str) -> str:
        if use_published_urls:
            return f"https://github.com/{vr.REPOSITORY}/releases/download/app-v{version}/{pkg}"
        return f"https://api.github.com/repos/{vr.REPOSITORY}/releases/assets/{asset_ids[pkg]}"

    platforms = {
        "windows-x86_64": {
            "url": url_for(f"Zownload_{version}_x64_en-US.msi"),
            "signature": (assets_dir / f"Zownload_{version}_x64_en-US.msi.sig").read_text(encoding="utf-8").strip(),
        },
        "windows-x86_64-msi": {
            "url": url_for(f"Zownload_{version}_x64_en-US.msi"),
            "signature": (assets_dir / f"Zownload_{version}_x64_en-US.msi.sig").read_text(encoding="utf-8").strip(),
        },
        "windows-x86_64-nsis": {
            "url": url_for(f"Zownload_{version}_x64-setup.exe"),
            "signature": (assets_dir / f"Zownload_{version}_x64-setup.exe.sig").read_text(encoding="utf-8").strip(),
        },
        "linux-x86_64": {
            "url": url_for(f"Zownload_{version}_amd64.AppImage"),
            "signature": (assets_dir / f"Zownload_{version}_amd64.AppImage.sig").read_text(encoding="utf-8").strip(),
        },
    }
    latest_bytes = (json.dumps({"version": version, "platforms": platforms}, indent=2) + "\n").encode("utf-8")
    (assets_dir / "latest.json").write_bytes(latest_bytes)
    asset_records.append(
        {
            "id": next_id,
            "name": "latest.json",
            "size": len(latest_bytes),
            "digest": f"sha256:{hashlib.sha256(latest_bytes).hexdigest()}",
            "browser_download_url": f"https://github.com/{vr.REPOSITORY}/releases/download/app-v{version}/latest.json",
        }
    )

    release = {
        "tag_name": f"app-v{version}",
        "draft": draft,
        "prerelease": prerelease,
        "assets": asset_records,
    }
    release_json = root / "release.json"
    release_json.write_text(json.dumps(release, indent=2), encoding="utf-8")
    return release_json, assets_dir, pubkey_b64, minisign_py, apksigner_py


class VerifyReleaseTests(unittest.TestCase):
    def test_exact_10_assets_pass_for_draft_and_prerelease(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            release_json, assets_dir, pubkey, minisign_py, apksigner_py = build_mock_release(root, draft=True, prerelease=False)
            release = json.loads(release_json.read_text(encoding="utf-8"))
            self.assertEqual(len(release["assets"]), 10)
            vr.verify_release_bundle(
                release=release,
                version="0.0.5",
                expected_state="draft",
                assets_dir=assets_dir,
                pubkey_b64=pubkey,
                cert_sha256=PINNED_CERT_SHA256,
                minisign_bin=str(minisign_py),
                apksigner_bin=str(apksigner_py),
            )

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            release_json, assets_dir, pubkey, minisign_py, apksigner_py = build_mock_release(
                root, draft=False, prerelease=True, use_published_urls=True
            )
            release = json.loads(release_json.read_text(encoding="utf-8"))
            vr.verify_release_bundle(
                release=release,
                version="0.0.5",
                expected_state="prerelease",
                assets_dir=assets_dir,
                pubkey_b64=pubkey,
                cert_sha256=PINNED_CERT_SHA256,
                minisign_bin=str(minisign_py),
                apksigner_bin=str(apksigner_py),
            )

    def test_rejects_missing_and_forbidden_assets(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            release_json, assets_dir, pubkey, minisign_py, apksigner_py = build_mock_release(root)
            base_release = json.loads(release_json.read_text(encoding="utf-8"))

            # Missing 1 asset (9 assets)
            missing_release = dict(base_release, assets=base_release["assets"][:-1])
            with self.assertRaises(ValueError):
                vr.verify_release_metadata(missing_release, "0.0.5", "draft")

            # Forbidden macOS, AAB, and compliance assets
            for bad_name in (
                "Zownload_0.0.5_aarch64.dmg",
                "Zownload_0.0.5_x86_64.app.tar.gz",
                "Zownload_0.0.5_arm64-v8a.aab",
                "SHA256SUMS.txt",
                "zownload-0.0.5-notices-and-recipes.tar.gz",
            ):
                extra_release = dict(base_release, assets=[*base_release["assets"], {"id": 999, "name": bad_name}])
                with self.assertRaises(ValueError):
                    vr.verify_release_metadata(extra_release, "0.0.5", "draft")

    def test_rejects_bad_latest_json_and_wrong_state(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            release_json, assets_dir, pubkey, minisign_py, apksigner_py = build_mock_release(root, draft=True, prerelease=False)
            release = json.loads(release_json.read_text(encoding="utf-8"))

            with self.assertRaises(ValueError):
                vr.verify_release_bundle(
                    release=release,
                    version="0.0.5",
                    expected_state="prerelease",
                    assets_dir=assets_dir,
                    pubkey_b64=pubkey,
                    cert_sha256=PINNED_CERT_SHA256,
                )

            latest_path = assets_dir / "latest.json"
            latest = json.loads(latest_path.read_text(encoding="utf-8"))
            bad_darwin = json.loads(json.dumps(latest))
            bad_darwin["platforms"]["darwin-aarch64"] = bad_darwin["platforms"]["linux-x86_64"]
            with self.assertRaises(ValueError):
                vr.verify_latest_json(bad_darwin, release, "0.0.5", assets_dir)

            bad_sig = json.loads(json.dumps(latest))
            bad_sig["platforms"]["linux-x86_64"]["signature"] = "tampered-sig"
            with self.assertRaises(ValueError):
                vr.verify_latest_json(bad_sig, release, "0.0.5", assets_dir)

    def test_rejects_bad_minisign_and_bad_apk(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            release_json, assets_dir, pubkey, minisign_py, apksigner_py = build_mock_release(root)
            release = json.loads(release_json.read_text(encoding="utf-8"))

            # Broken minisign that accepts tampered files must fail tamper check
            broken_minisign = root / "broken_minisign.py"
            broken_minisign.write_text("raise SystemExit(0)\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                vr.verify_minisign_signatures(assets_dir, "0.0.5", pubkey, str(broken_minisign))

            # Wrong APK certificate SHA-256
            wrong_cert = "0" * 64
            with self.assertRaises(ValueError):
                vr.verify_android_apk_asset(
                    assets_dir / "Zownload_0.0.5_arm64-v8a.apk",
                    "0.0.5",
                    wrong_cert,
                    apksigner_bin=str(apksigner_py),
                )

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _, assets_dir, _, _, apksigner_py = build_mock_release(root, extra_abi_apk=True)
            with self.assertRaises(ValueError):
                vr.verify_android_apk_asset(
                    assets_dir / "Zownload_0.0.5_arm64-v8a.apk",
                    "0.0.5",
                    PINNED_CERT_SHA256,
                    apksigner_bin=str(apksigner_py),
                )

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _, assets_dir, _, _, apksigner_py = build_mock_release(root, legacy_apk=True)
            with self.assertRaises(ValueError):
                vr.verify_android_apk_asset(
                    assets_dir / "Zownload_0.0.5_arm64-v8a.apk",
                    "0.0.5",
                    PINNED_CERT_SHA256,
                    apksigner_bin=str(apksigner_py),
                )


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(VerifyReleaseTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    sys.exit(0 if result.wasSuccessful() else 1)
