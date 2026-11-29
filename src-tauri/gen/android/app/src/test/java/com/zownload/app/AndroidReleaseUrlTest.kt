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

    @Test
    fun releasesApiAllowlistRestrictsReleaseToOfficialGitHubAndAllowsLoopbackOnlyInDebug() {
        val official = "https://api.github.com/repos/zahidzta/zownload_application/releases/latest"
        assertTrue(isAllowedAndroidReleasesApiUrl(official, isDebug = false))
        assertTrue(isAllowedAndroidReleasesApiUrl(official, isDebug = true))

        assertFalse(isAllowedAndroidReleasesApiUrl("http://127.0.0.1:18550/releases/latest", isDebug = false))
        assertTrue(isAllowedAndroidReleasesApiUrl("http://127.0.0.1:18550/releases/latest", isDebug = true))
        assertTrue(isAllowedAndroidReleasesApiUrl("http://localhost:18550/releases/latest", isDebug = true))

        assertFalse(isAllowedAndroidReleasesApiUrl("https://evil.example/releases/latest", isDebug = false))
        assertFalse(isAllowedAndroidReleasesApiUrl("https://evil.example/releases/latest", isDebug = true))
    }

    @Test
    fun developerUrlAllowlistPermitsOnlyAuthorAndRepositoryHttpsLinks() {
        assertTrue(isAllowedDeveloperUrl("https://github.com/zahidzta"))
        assertTrue(isAllowedDeveloperUrl("https://github.com/zahidzta/zownload_application"))
        assertFalse(isAllowedDeveloperUrl("http://github.com/zahidzta"))
        assertFalse(isAllowedDeveloperUrl("https://github.com/zahidzta/other"))
        assertFalse(isAllowedDeveloperUrl("https://example.com"))
    }
}
