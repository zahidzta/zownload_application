// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import android.os.SystemClock
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class AndroidAppUpdateDeviceTest {
    @Test
    fun startupCheckThrottles24hAndSettingsOpensVerifiedApkLink() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixtureUrl = DeviceTestHelpers.decodeUrl("releasesFixtureUrlB64")
        val expectedApkUrl =
            "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk"

        val stateCandidates = listOf(
            File(context.filesDir, "app-update.json"),
            File(context.dataDir, "app-update.json"),
        )
        stateCandidates.forEach { if (it.exists()) it.delete() }
        val fixtureFiles = listOf(
            File(context.filesDir, "app-update-fixture-url.txt"),
            File(context.dataDir, "app-update-fixture-url.txt"),
        )
        fixtureFiles.forEach { it.writeText(fixtureUrl) }

        var activity: MainActivity? = null
        try {
            val opened = DeviceTestHelpers.openMainWebView(instrumentation)
            activity = opened.first
            val view = opened.second

            val deadline = SystemClock.elapsedRealtime() + 30_000
            var parsedState: JSONObject? = null
            while (SystemClock.elapsedRealtime() < deadline) {
                val candidateFile = stateCandidates.firstOrNull { it.isFile }
                if (candidateFile != null) {
                    val candidate = JSONObject(candidateFile.readText())
                    if (candidate.optString("latest") == "0.0.9") {
                        parsedState = candidate
                        break
                    }
                }
                Thread.sleep(200)
            }
            assertTrue("Startup app-update check did not record 0.0.9 in app-update.json", parsedState != null)
            assertEquals(expectedApkUrl, parsedState!!.optString("latestUrl"))
            val firstCheckedAt = parsedState.optLong("checkedAt", 0L)
            assertTrue("checkedAt must be populated", firstCheckedAt > 0L)

            // Calling app_update_check again within 24 hours must stay throttled.
            val secondCheck = JSONObject(DeviceTestHelpers.invoke(instrumentation, view, "app_update_check"))
            assertEquals("0.0.9", secondCheck.optString("latest"))
            assertEquals(true, secondCheck.optBoolean("updateAvailable"))
            assertEquals(firstCheckedAt, secondCheck.optLong("checkedAt", -1L))

            // Open Settings in the React UI and verify Download new APK appears.
            val openedSettings = DeviceTestHelpers.evaluate(
                instrumentation,
                view,
                """
                (() => {
                  const btn = [...document.querySelectorAll('button')]
                    .find(b => b.getAttribute('aria-label') === 'Settings' || b.textContent.trim() === 'Settings');
                  if (!btn) return 'missing';
                  btn.click();
                  return 'clicked';
                })()
                """.trimIndent(),
            )
            assertEquals("clicked", openedSettings)

            val buttonDeadline = SystemClock.elapsedRealtime() + 15_000
            var foundApkButton = false
            while (SystemClock.elapsedRealtime() < buttonDeadline) {
                val found = DeviceTestHelpers.evaluate(
                    instrumentation,
                    view,
                    """
                    (() => {
                      const btn = [...document.querySelectorAll('button')]
                        .find(b => b.textContent.trim() === 'Download new APK');
                      return btn ? 'found' : 'waiting';
                    })()
                    """.trimIndent(),
                )
                if (found == "found") {
                    foundApkButton = true
                    break
                }
                Thread.sleep(150)
            }
            assertTrue("Download new APK button did not render in Android Settings", foundApkButton)

            val focusDeadline = SystemClock.elapsedRealtime() + 10_000
            var hadFocus = false
            while (SystemClock.elapsedRealtime() < focusDeadline) {
                instrumentation.runOnMainSync { hadFocus = activity!!.hasWindowFocus() }
                if (hadFocus) break
                Thread.sleep(100)
            }
            assertTrue("MainActivity did not gain window focus before clicking Download new APK", hadFocus)

            val clickedApkButton = DeviceTestHelpers.evaluate(
                instrumentation,
                view,
                """
                (() => {
                  const btn = [...document.querySelectorAll('button')]
                    .find(b => b.textContent.trim() === 'Download new APK');
                  if (!btn) return 'missing';
                  btn.click();
                  return 'clicked';
                })()
                """.trimIndent(),
            )
            assertEquals("clicked", clickedApkButton)

            val handoffDeadline = SystemClock.elapsedRealtime() + 15_000
            var leftApp = false
            while (SystemClock.elapsedRealtime() < handoffDeadline) {
                instrumentation.runOnMainSync { leftApp = !activity!!.hasWindowFocus() }
                if (leftApp) break
                Thread.sleep(150)
            }
            assertTrue("Intent.ACTION_VIEW did not hand off focus to a browser/chooser", leftApp)
            Log.i(TAG, "FR76_HANDOFF_VERIFIED expectedUrl=$expectedApkUrl checkedAt=$firstCheckedAt")
        } finally {
            fixtureFiles.forEach { it.delete() }
            instrumentation.uiAutomation.executeShellCommand("input keyevent 4").close()
        }
    }

    companion object {
        private const val TAG = "Zownload5C04"
    }
}
