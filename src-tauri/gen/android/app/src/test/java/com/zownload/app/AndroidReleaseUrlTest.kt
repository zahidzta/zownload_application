// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AndroidReleaseUrlTest {
    @Test
    fun acceptsOnlyExactHttpsArm64ApkReleaseUrls() {
        assertTrue(
            isAllowedAndroidReleaseApkUrl(
                "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk",
            ),
        )
        assertTrue(
            isAllowedAndroidReleaseApkUrl(
                "https://github.com/zahidzta/zownload_application/releases/download/app-v1.12.3/Zownload_1.12.3_arm64-v8a.apk",
            ),
        )
    }

    @Test
    fun rejectsHttpWrongAbiAabMismatchedVersionAndUntrustedHosts() {
        assertFalse(
            isAllowedAndroidReleaseApkUrl(
                "http://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk",
            ),
        )
        assertFalse(
            isAllowedAndroidReleaseApkUrl(
                "https://evil.example/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk",
            ),
        )
        assertFalse(
            isAllowedAndroidReleaseApkUrl(
                "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_armeabi-v7a.apk",
            ),
        )
        assertFalse(
            isAllowedAndroidReleaseApkUrl(
                "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.aab",
            ),
        )
        assertFalse(
            isAllowedAndroidReleaseApkUrl(
                "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.8_arm64-v8a.apk",
            ),
        )
        assertFalse(
            isAllowedAndroidReleaseApkUrl(
                "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk?token=abc",
            ),
        )
    }
}
