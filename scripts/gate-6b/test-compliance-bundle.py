# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Unit tests for Gate 6B compliance bundle determinism, verification, and license audit."""

from __future__ import annotations

from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest


def load_module(filename: str, name: str):
    path = Path(__file__).resolve().with_name(filename)
    spec = spec_from_file_location(name, path)
    assert spec and spec.loader
    mod = module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


bcb = load_module("build-compliance-bundle.py", "build_compliance_bundle")
vr = load_module("verify-release.py", "verify_release")
REPO_ROOT = Path(__file__).resolve().parents[2]


class ComplianceBundleTests(unittest.TestCase):
    def test_audit_licenses_has_zero_unresolved_gaps(self) -> None:
        report = bcb.run_license_audit(REPO_ROOT)
        self.assertEqual(report["unresolvedCount"], 0)
        self.assertGreaterEqual(report["npm"]["totalPackages"], 190)
        self.assertGreaterEqual(report["cargo"]["totalPackages"], 490)
        self.assertEqual(report["android"]["mavenArtifactCount"], 79)
        self.assertEqual(report["android"]["projectModuleCount"], 2)

    def test_audit_rejects_missing_or_incompatible_license(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / "package-lock.json"
            lock_path.write_text(
                json.dumps({"packages": {"": {}, "node_modules/bad-pkg": {"license": "PROPRIETARY"}}}),
                encoding="utf-8",
            )
            audit = bcb.audit_npm_licenses(lock_path)
            self.assertEqual(len(audit["unresolved"]), 1)
            self.assertFalse(bcb.is_gpl3_compatible_expression("GPL-2.0-only"))
            self.assertTrue(bcb.is_gpl3_compatible_expression("MIT OR Apache-2.0 OR LGPL-2.1-or-later"))

    def test_build_is_deterministic_and_verify_detects_tamper(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out1 = root / "run1"
            out2 = root / "run2"
            bcb.build_compliance_bundle(repo_root=REPO_ROOT, version="0.0.5", output_dir=out1)
            bcb.build_compliance_bundle(repo_root=REPO_ROOT, version="0.0.5", output_dir=out2)

            files1 = sorted(p.name for p in out1.iterdir())
            files2 = sorted(p.name for p in out2.iterdir())
            self.assertEqual(files1, files2)
            for fname in files1:
                self.assertEqual((out1 / fname).read_bytes(), (out2 / fname).read_bytes(), f"{fname} was not deterministic")

            bcb.verify_compliance_dir(out1)

            # Tamper 1 byte in archive -> must fail
            tar_file = out1 / "zownload-0.0.5-notices-and-recipes.tar.gz"
            tar_file.write_bytes(tar_file.read_bytes() + b"\x00")
            with self.assertRaises(ValueError):
                bcb.verify_compliance_dir(out1)

            # Extra unlisted file -> must fail
            shutil.copy2(out2 / "zownload-0.0.5-notices-and-recipes.tar.gz", tar_file)
            bcb.verify_compliance_dir(out1)
            extra = out1 / "unexpected.txt"
            extra.write_text("oops", encoding="utf-8")
            with self.assertRaises(ValueError):
                bcb.verify_compliance_dir(out1)
            extra.unlink()

            # Missing listed file -> must fail
            (out1 / "zownload-0.0.5-compliance-manifest.json").unlink()
            with self.assertRaises(ValueError):
                bcb.verify_compliance_dir(out1)

    def test_app_release_verifier_rejects_compliance_assets(self) -> None:
        self.assertIn("compliance", vr.classify_forbidden_asset("SHA256SUMS.txt"))
        self.assertIn("compliance", vr.classify_forbidden_asset("zownload-0.0.5-notices-and-recipes.tar.gz"))


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(ComplianceBundleTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    sys.exit(0 if result.wasSuccessful() else 1)
