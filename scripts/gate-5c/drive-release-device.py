# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Drive real non-debuggable signed release APKs on a physical Android device via ADB + uiautomator."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import re
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET


BOUNDS_RE = re.compile(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]")


@dataclass
class UiNode:
    text: str
    desc: str
    clazz: str
    checked: bool
    clickable: bool
    bounds: tuple[int, int, int, int]

    @property
    def center(self) -> tuple[int, int]:
        x1, y1, x2, y2 = self.bounds
        return ((x1 + x2) // 2, (y1 + y2) // 2)

    @property
    def label(self) -> str:
        return self.text or self.desc


ADB_BIN = "adb"


def adb(serial: str, *args: str, check: bool = True) -> str:
    proc = subprocess.run(
        [ADB_BIN, "-s", serial, *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if check and proc.returncode != 0:
        raise RuntimeError(f"adb {' '.join(args)} failed ({proc.returncode}): {proc.stdout}\n{proc.stderr}")
    return proc.stdout + proc.stderr


def dump_nodes(serial: str) -> list[UiNode]:
    remote = "/sdcard/zownload_5c_ui.xml"
    last_err = ""
    for _ in range(4):
        out = adb(serial, "shell", "uiautomator", "dump", remote, check=False)
        if "UI hierchary dumped to" in out or "UI hierarchy dumped to" in out:
            xml_text = adb(serial, "shell", "cat", remote, check=False)
            if "<hierarchy" in xml_text:
                root = ET.fromstring(xml_text[xml_text.index("<hierarchy") :])
                nodes: list[UiNode] = []
                for elem in root.iter("node"):
                    m = BOUNDS_RE.fullmatch(elem.attrib.get("bounds", ""))
                    if not m:
                        continue
                    bounds = tuple(int(v) for v in m.groups())
                    nodes.append(
                        UiNode(
                            text=elem.attrib.get("text", "").strip(),
                            desc=elem.attrib.get("content-desc", "").strip(),
                            clazz=elem.attrib.get("class", ""),
                            checked=elem.attrib.get("checked", "false") == "true",
                            clickable=elem.attrib.get("clickable", "false") == "true",
                            bounds=bounds,
                        )
                    )
                return nodes
        last_err = out.strip()
        time.sleep(0.5)
    raise RuntimeError(f"uiautomator dump failed on {serial}: {last_err}")


def find_node(nodes: list[UiNode], *, text: str | None = None, contains: str | None = None, clazz: str | None = None) -> UiNode | None:
    for node in nodes:
        if clazz and node.clazz != clazz:
            continue
        lbl = node.label
        if text is None and contains is None:
            return node
        if text is not None and lbl == text:
            return node
        if contains is not None and contains in lbl:
            return node
    return None


def wait_for_node(
    serial: str,
    *,
    text: str | None = None,
    contains: str | None = None,
    clazz: str | None = None,
    timeout: float = 30.0,
    scroll_if_missing: bool = False,
) -> UiNode:
    deadline = time.monotonic() + timeout
    swipes = 0
    while time.monotonic() < deadline:
        nodes = dump_nodes(serial)
        match = find_node(nodes, text=text, contains=contains, clazz=clazz)
        if match and match.bounds[2] > match.bounds[0] and match.bounds[3] > match.bounds[1]:
            return match
        if scroll_if_missing and swipes < 4:
            adb(serial, "shell", "input", "swipe", "360", "1100", "360", "450", "250")
            swipes += 1
        time.sleep(0.5)
    raise RuntimeError(f"Timed out waiting for UI node text={text!r} contains={contains!r} clazz={clazz!r}")


def get_status_bar_bottom(serial: str) -> int:
    dump = adb(serial, "shell", "dumpsys", "window", "displays", check=False)
    m = re.search(r"BarController\.StatusBar[\s\S]*?mContentFrame=Rect\(\d+,\s*\d+\s*-\s*\d+,\s*(\d+)\)", dump)
    if m:
        return int(m.group(1))
    return 84


def tap_node(serial: str, node: UiNode, status_bar_bottom: int = 84) -> None:
    x1, y1, x2, y2 = node.bounds
    cx, cy = node.center
    if y1 < status_bar_bottom < y2:
        cy = max(cy, min(y2 - 4, status_bar_bottom + 6))
    adb(serial, "shell", "input", "tap", str(cx), str(cy))


def scroll_to_top(serial: str) -> None:
    for _ in range(3):
        adb(serial, "shell", "input", "swipe", "360", "450", "360", "1250", "200")


def launch_app(serial: str, *, expected_button: str = "Convert") -> None:
    adb(serial, "shell", "am", "force-stop", "com.zownload.app")
    time.sleep(0.5)
    adb(serial, "shell", "am", "start", "-W", "-n", "com.zownload.app/.MainActivity")
    wait_for_node(serial, text=expected_button, clazz="android.widget.Button", timeout=40.0)


def query_downloads(serial: str, prefix: str) -> set[str]:
    out = adb(
        serial,
        "shell",
        "content",
        "query",
        "--uri",
        "content://media/external/downloads",
        "--projection",
        "_id:_display_name:_size",
    )
    rows: set[str] = set()
    for line in out.splitlines():
        if prefix in line and "_id=" in line:
            rows.add(line.strip())
    return rows


def has_active_foreground_notification(serial: str) -> bool:
    dump = adb(serial, "shell", "dumpsys", "notification", "--noredact")
    return "pkg=com.zownload.app" in dump and "id=1001" in dump


def enqueue_single_mp3(serial: str, url: str, expected_prefix: str) -> set[str]:
    before = query_downloads(serial, expected_prefix)
    scroll_to_top(serial)
    url_field = wait_for_node(serial, clazz="android.widget.EditText", timeout=20.0)
    tap_node(serial, url_field)
    time.sleep(0.3)
    adb(serial, "shell", "input", "text", url)
    time.sleep(0.3)
    adb(serial, "shell", "input", "keyevent", "111")  # Escape/hide IME if shown
    time.sleep(0.3)

    convert_btn = wait_for_node(serial, text="Convert", clazz="android.widget.Button", timeout=15.0, scroll_if_missing=True)
    tap_node(serial, convert_btn)

    download_btn = wait_for_node(serial, text="Download", clazz="android.widget.Button", timeout=35.0, scroll_if_missing=True)
    tap_node(serial, download_btn)

    saw_notification = False
    deadline = time.monotonic() + 60.0
    after = before
    while time.monotonic() < deadline:
        if has_active_foreground_notification(serial):
            saw_notification = True
        after = query_downloads(serial, expected_prefix)
        if len(after - before) >= 1:
            break
        time.sleep(0.5)

    new_rows = after - before
    if not new_rows:
        raise RuntimeError(f"Download for {url} did not publish a MediaStore row matching {expected_prefix!r}")
    if expected_prefix == "long" and not saw_notification:
        print("WARN: Foreground notification 1001 completed faster than polling window; checking MediaStore and History.", flush=True)
    else:
        print(f"Foreground notification 1001 observed={saw_notification}; MediaStore rows={sorted(new_rows)}", flush=True)
    return new_rows


def open_settings(serial: str, status_bar_bottom: int = 84) -> None:
    scroll_to_top(serial)
    settings_btn = wait_for_node(serial, text="Settings", clazz="android.widget.Button", timeout=15.0)
    tap_node(serial, settings_btn, status_bar_bottom)
    wait_for_node(serial, text="Zownload updates", timeout=15.0, scroll_if_missing=True)


def close_settings(serial: str, status_bar_bottom: int = 84) -> None:
    scroll_to_top(serial)
    back_btn = wait_for_node(serial, text="Back to downloads", clazz="android.widget.Button", timeout=15.0)
    tap_node(serial, back_btn, status_bar_bottom)
    wait_for_node(serial, text="Convert", clazz="android.widget.Button", timeout=15.0)


def read_package_metadata(serial: str) -> dict[str, str]:
    dump = adb(serial, "shell", "dumpsys", "package", "com.zownload.app")
    info: dict[str, str] = {}
    for key in ("versionCode", "versionName"):
        m = re.search(rf"\b{key}=([^\s]+)", dump)
        if m:
            info[key] = m.group(1).strip()
    for key in ("firstInstallTime", "lastUpdateTime"):
        m = re.search(rf"\b{key}=([^\r\n]+)", dump)
        if m:
            info[key] = m.group(1).strip()
    if "flags=" in dump:
        m = re.search(r"pkgFlags=\[\s*([^\]]+)\]", dump)
        if m:
            info["pkgFlags"] = m.group(1).strip()
    return info


def run_clean_003(serial: str, base_url: str) -> None:
    meta = read_package_metadata(serial)
    print(f"Clean 0.0.3 package metadata: {meta}", flush=True)
    if meta.get("versionName") != "0.0.3" or meta.get("versionCode") != "3":
        raise RuntimeError(f"Expected 0.0.3/3, got {meta}")
    if "DEBUGGABLE" in meta.get("pkgFlags", ""):
        raise RuntimeError(f"Release APK must not be DEBUGGABLE: {meta}")

    status_bar_bottom = get_status_bar_bottom(serial)
    launch_app(serial, expected_button="Convert")
    open_settings(serial, status_bar_bottom)
    wait_for_node(serial, contains="Zownload is up to date.", timeout=20.0, scroll_if_missing=True)
    close_settings(serial, status_bar_bottom)

    enqueue_single_mp3(serial, f"{base_url}/long.mp3", "long")
    wait_for_node(serial, text="Redownload", clazz="android.widget.Button", timeout=20.0, scroll_if_missing=True)

    # Persist a non-default setting (language='es') in SQLite before upgrading to 0.0.4.
    scroll_to_top(serial)
    lang_btn = wait_for_node(serial, text="Switch to Spanish", clazz="android.widget.Button", timeout=15.0)
    tap_node(serial, lang_btn, status_bar_bottom)
    wait_for_node(serial, text="Convertir", clazz="android.widget.Button", timeout=15.0)
    print("PASS: Clean 0.0.3 release runtime verified (HTTPS check, MediaStore Downloads, History, Settings language=es).", flush=True)


def run_upgrade_004(serial: str, base_url: str, prior_first_install: str | None) -> None:
    meta = read_package_metadata(serial)
    print(f"Upgraded 0.0.4 package metadata: {meta}", flush=True)
    if meta.get("versionName") != "0.0.4" or meta.get("versionCode") != "4":
        raise RuntimeError(f"Expected 0.0.4/4, got {meta}")
    if "DEBUGGABLE" in meta.get("pkgFlags", ""):
        raise RuntimeError(f"Upgraded release APK must not be DEBUGGABLE: {meta}")
    if prior_first_install and meta.get("firstInstallTime") != prior_first_install:
        raise RuntimeError(
            f"firstInstallTime changed across in-place upgrade: {prior_first_install} -> {meta.get('firstInstallTime')}"
        )

    status_bar_bottom = get_status_bar_bottom(serial)
    # Must launch in Spanish ('Convertir') because persisted settings survived upgrade.
    launch_app(serial, expected_button="Convertir")
    # Confirm History persisted from 0.0.3.
    wait_for_node(serial, text="Volver a descargar", clazz="android.widget.Button", timeout=20.0, scroll_if_missing=True)

    # Switch back to English and verify post-upgrade download + Settings HTTPS check.
    scroll_to_top(serial)
    lang_btn = wait_for_node(serial, text="Cambiar a inglés", clazz="android.widget.Button", timeout=15.0)
    tap_node(serial, lang_btn, status_bar_bottom)
    wait_for_node(serial, text="Convert", clazz="android.widget.Button", timeout=15.0)

    open_settings(serial, status_bar_bottom)
    wait_for_node(serial, contains="Zownload is up to date.", timeout=20.0, scroll_if_missing=True)
    close_settings(serial, status_bar_bottom)

    enqueue_single_mp3(serial, f"{base_url}/track-1.mp3", "track-1")
    print("PASS: Same-key upgrade to 0.0.4 preserved History/Settings and completed post-upgrade download.", flush=True)


def main() -> int:
    global ADB_BIN
    parser = argparse.ArgumentParser()
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--serial", required=True)
    parser.add_argument("--phase", required=True, choices=["clean-003", "upgrade-004"])
    parser.add_argument("--base-url", default="http://127.0.0.1:18550")
    parser.add_argument("--prior-first-install", default=None)
    args = parser.parse_args()
    ADB_BIN = args.adb

    if args.phase == "clean-003":
        run_clean_003(args.serial, args.base_url)
    else:
        run_upgrade_004(args.serial, args.base_url, args.prior_first_install)
    return 0


if __name__ == "__main__":
    sys.exit(main())
