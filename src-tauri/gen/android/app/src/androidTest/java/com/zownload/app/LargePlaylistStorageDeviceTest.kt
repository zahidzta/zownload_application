// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import android.content.Context
import android.os.Environment
import android.os.SystemClock
import android.provider.MediaStore
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import java.util.zip.CRC32
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class LargePlaylistStorageDeviceTest {
    @Test
    fun largeMixedPlaylistZipStaysStorageBoundedAndVerifiesAllStoredEntries() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val playlistUrl = DeviceTestHelpers.decodeUrl("largePlaylistUrlB64")
        DeviceTestHelpers.deleteDownloadsByPrefix(context, LARGE_ZIP_PREFIX)
        val (activity, view) = DeviceTestHelpers.openMainWebView(instrumentation)
        var originalSettings: JSONObject? = null
        var originalNotificationIds = emptySet<String>()
        var itemId: String? = null
        val stopSampling = AtomicBoolean(false)
        var samplerThread: Thread? = null

        try {
            originalSettings = JSONObject(DeviceTestHelpers.invoke(instrumentation, view, "get_settings"))
            originalNotificationIds = errorNotifications(instrumentation, view).map { it.optString("id") }.toSet()
            val zipSettings = JSONObject(originalSettings.toString()).put("zipPlaylists", true)
            DeviceTestHelpers.invoke(instrumentation, view, "set_settings", JSONObject().put("settings", zipSettings))

            val beforeMaxHistory = DeviceTestHelpers.maxHistoryId(DeviceTestHelpers.history(instrumentation, view))
            val id = DeviceTestHelpers.enqueue(
                instrumentation,
                view,
                playlistUrl,
                "mp3",
                JSONObject().put("type", "max"),
                isPlaylist = true,
            )
            itemId = id

            var sampleCount = 0L
            var peakEngineItemDirs = 0
            var peakEngineCacheFiles = 0
            var peakEngineCacheBytes = 0L
            var peakZipWorkBytes = 0L
            val engineCacheRoot = File(context.cacheDir, "zownload-engine")
            val zipWorkDataDir = File(context.dataDir, "android-zip/$id")
            val zipWorkFilesDir = File(context.filesDir, "android-zip/$id")

            samplerThread = Thread {
                while (!stopSampling.get()) {
                    val itemDirs = engineCacheRoot.listFiles()
                        ?.filter { it.name == id || it.name.startsWith("${id}_") }
                        .orEmpty()
                    var currentFiles = 0
                    var currentBytes = 0L
                    for (dir in itemDirs) {
                        val (count, bytes) = measureDirectory(dir)
                        currentFiles += count
                        currentBytes += bytes
                    }
                    val (_, dataZipBytes) = measureDirectory(zipWorkDataDir)
                    val (_, filesZipBytes) = measureDirectory(zipWorkFilesDir)
                    val zipMetaBytes = dataZipBytes + filesZipBytes

                    sampleCount++
                    if (itemDirs.size > peakEngineItemDirs) peakEngineItemDirs = itemDirs.size
                    if (currentFiles > peakEngineCacheFiles) peakEngineCacheFiles = currentFiles
                    if (currentBytes > peakEngineCacheBytes) peakEngineCacheBytes = currentBytes
                    if (zipMetaBytes > peakZipWorkBytes) peakZipWorkBytes = zipMetaBytes
                    try {
                        Thread.sleep(15)
                    } catch (_: InterruptedException) {
                        break
                    }
                }
            }.apply {
                isDaemon = true
                start()
            }

            val deadline = SystemClock.elapsedRealtime() + 420_000
            var completed = false
            while (SystemClock.elapsedRealtime() < deadline) {
                val queue = DeviceTestHelpers.queue(instrumentation, view)
                val item = queue.firstOrNull { it.optString("id") == id }
                if (item?.optString("status") == "failed") {
                    throw AssertionError("Large playlist ZIP failed: ${item.optJSONObject("error")}")
                }
                if (item == null) {
                    val fatalNotice = errorNotifications(instrumentation, view)
                        .firstOrNull {
                            it.optString("id") == id &&
                                !it.optJSONObject("error")?.optString("detail").orEmpty()
                                    .startsWith("playlist_summary:")
                        }
                    if (fatalNotice != null) {
                        throw AssertionError("Large playlist ZIP failed: ${fatalNotice.optJSONObject("error")}")
                    }
                }
                val history = DeviceTestHelpers.history(instrumentation, view)
                if (history.any {
                        it.optLong("id", 0L) > beforeMaxHistory &&
                            it.optJSONObject("request")?.optString("url") == playlistUrl
                    } && queue.none { it.optString("id") == id }
                ) {
                    completed = true
                    break
                }
                Thread.sleep(250)
            }
            assertTrue("Large playlist ZIP did not complete in time", completed)
            itemId = null

            stopSampling.set(true)
            samplerThread.join(5_000)

            assertTrue("Expected at least 20 storage samples, saw $sampleCount", sampleCount >= 20)
            assertTrue(
                "Expected at most 1 concurrent entry cache directory, saw $peakEngineItemDirs",
                peakEngineItemDirs <= 1,
            )
            assertTrue(
                "Engine cache exceeded current-entry bound (peak=$peakEngineCacheBytes bytes)",
                peakEngineCacheBytes < 12_000_000L,
            )
            assertTrue(
                "App-private ZIP metadata exceeded bound (peak=$peakZipWorkBytes bytes)",
                peakZipWorkBytes < 256_000L,
            )

            // Verify zero leftover entry directories or ZIP journals.
            val leftovers = engineCacheRoot.listFiles()
                ?.filter { it.name == id || it.name.startsWith("${id}_") }
                .orEmpty()
            assertTrue("Leftover engine work files found: $leftovers", leftovers.isEmpty())
            assertFalse("Leftover data android-zip work dir exists", zipWorkDataDir.exists())
            assertFalse("Leftover files android-zip work dir exists", zipWorkFilesDir.exists())

            // Verify mixed-playlist summary notification for 12 succeeded + 1 failed.
            val newNotifications = errorNotifications(instrumentation, view)
                .filter { it.optString("id") !in originalNotificationIds }
            assertTrue(
                "Expected playlist_summary:12:1 notification, saw $newNotifications",
                newNotifications.any {
                    it.optJSONObject("error")?.optString("detail") == "playlist_summary:12:1"
                },
            )
            assertTrue(
                "Foreground download notification remained active after completion",
                DeviceTestHelpers.activeDownloadNotification(context) == null,
            )

            // Verify MediaStore published ZIP and all 12 Stored entries + CRCs.
            val publishedUris = DeviceTestHelpers.findDownloadsByTitlePrefix(context, LARGE_ZIP_PREFIX)
            assertEquals("Expected one published large playlist ZIP in Downloads", 1, publishedUris.size)
            val publishedUri = publishedUris.single()

            context.contentResolver.query(
                publishedUri,
                arrayOf(
                    MediaStore.Downloads.IS_PENDING,
                    MediaStore.Downloads.MIME_TYPE,
                    MediaStore.Downloads.RELATIVE_PATH,
                    MediaStore.Downloads.SIZE,
                ),
                null,
                null,
                null,
            )?.use { cursor ->
                assertTrue("Published large ZIP row missing", cursor.moveToFirst())
                assertEquals(0, cursor.getInt(0))
                assertEquals("application/zip", cursor.getString(1))
                assertEquals("${Environment.DIRECTORY_DOWNLOADS}/", cursor.getString(2))
            } ?: throw AssertionError("Could not query published large ZIP row")

            val verifyCopy = File(context.cacheDir, "verify-large-$id.zip")
            try {
                context.contentResolver.openInputStream(publishedUri)!!.use { input ->
                    verifyCopy.outputStream().use { output -> input.copyTo(output) }
                }
                val publishedBytes = verifyCopy.length()
                assertTrue("Published large ZIP too small ($publishedBytes bytes)", publishedBytes > 24_000_000L)
                assertTrue(
                    "Peak cache ($peakEngineCacheBytes) was not strictly less than half of published archive ($publishedBytes)",
                    peakEngineCacheBytes * 2 < publishedBytes,
                )

                val expectedNames = listOf(
                    "track-01.mp3",
                    "track-02.mp3",
                    "track-03.mp3",
                    "track-04.mp3",
                    "track-05.mp3",
                    "repeat-track.mp3",
                    "repeat-track (1).mp3",
                    "track-06.mp3",
                    "track-07.mp3",
                    "track-08.mp3",
                    "track-09.mp3",
                    "track-10.mp3",
                )
                ZipFile(verifyCopy).use { zf ->
                    val entries = zf.entries().toList()
                    assertEquals(expectedNames, entries.map { it.name })
                    for (entry in entries) {
                        assertEquals("Entry ${entry.name} is not STORED", ZipEntry.STORED, entry.method)
                        assertTrue("Entry ${entry.name} smaller than 2 MB (${entry.size})", entry.size >= 2_000_000L)
                        val crc = CRC32()
                        var readTotal = 0L
                        zf.getInputStream(entry).use { stream ->
                            val buf = ByteArray(32 * 1024)
                            while (true) {
                                val n = stream.read(buf)
                                if (n < 0) break
                                crc.update(buf, 0, n)
                                readTotal += n
                            }
                        }
                        assertEquals("Entry ${entry.name} readback byte count mismatch", entry.size, readTotal)
                        assertEquals("Entry ${entry.name} CRC mismatch", entry.crc, crc.value)
                    }
                    Log.i(
                        TAG,
                        "LARGE_ZIP_METRICS item=$id samples=$sampleCount peakDirs=$peakEngineItemDirs " +
                            "peakCacheFiles=$peakEngineCacheFiles peakCacheBytes=$peakEngineCacheBytes " +
                            "peakZipMetaBytes=$peakZipWorkBytes publishedBytes=$publishedBytes entries=${entries.size}",
                    )
                }
            } finally {
                verifyCopy.delete()
            }
        } finally {
            stopSampling.set(true)
            samplerThread?.join(2_000)
            itemId?.let { id ->
                try {
                    DeviceTestHelpers.invoke(instrumentation, view, "remove_download", JSONObject().put("id", id))
                } catch (_: Throwable) {
                }
            }
            try {
                errorNotifications(instrumentation, view)
                    .filter { it.optString("id") !in originalNotificationIds }
                    .forEach {
                        DeviceTestHelpers.invoke(
                            instrumentation,
                            view,
                            "dismiss_error_notification",
                            JSONObject().put("id", it.getString("id")),
                        )
                    }
            } catch (_: Throwable) {
            }
            DeviceTestHelpers.deleteDownloadsByPrefix(context, LARGE_ZIP_PREFIX)
            originalSettings?.let {
                try {
                    DeviceTestHelpers.invoke(instrumentation, view, "set_settings", JSONObject().put("settings", it))
                } catch (_: Throwable) {
                }
            }
            instrumentation.runOnMainSync { activity.finish() }
        }
    }

    @Test
    fun sequentialPlaylistZipOffPublishesIndividualFilesWithCollisionAndZeroLeftovers() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val playlistUrl = DeviceTestHelpers.decodeUrl("sequentialPlaylistUrlB64")
        DeviceTestHelpers.deleteDownloadsByPrefix(context, SEQUENTIAL_PREFIX)
        val (activity, view) = DeviceTestHelpers.openMainWebView(instrumentation)
        var originalSettings: JSONObject? = null
        var itemId: String? = null

        try {
            originalSettings = JSONObject(DeviceTestHelpers.invoke(instrumentation, view, "get_settings"))
            val seqSettings = JSONObject(originalSettings.toString()).put("zipPlaylists", false)
            DeviceTestHelpers.invoke(instrumentation, view, "set_settings", JSONObject().put("settings", seqSettings))

            val beforeMaxHistory = DeviceTestHelpers.maxHistoryId(DeviceTestHelpers.history(instrumentation, view))
            val id = DeviceTestHelpers.enqueue(
                instrumentation,
                view,
                playlistUrl,
                "mp3",
                JSONObject().put("type", "max"),
                isPlaylist = true,
            )
            itemId = id

            val deadline = SystemClock.elapsedRealtime() + 180_000
            var completed = false
            while (SystemClock.elapsedRealtime() < deadline) {
                val queue = DeviceTestHelpers.queue(instrumentation, view)
                val item = queue.firstOrNull { it.optString("id") == id }
                if (item?.optString("status") == "failed") {
                    throw AssertionError("Sequential playlist failed: ${item.optJSONObject("error")}")
                }
                if (item == null) {
                    val fatalNotice = errorNotifications(instrumentation, view)
                        .firstOrNull {
                            it.optString("id") == id &&
                                !it.optJSONObject("error")?.optString("detail").orEmpty()
                                    .startsWith("playlist_summary:")
                        }
                    if (fatalNotice != null) {
                        throw AssertionError("Sequential playlist failed: ${fatalNotice.optJSONObject("error")}")
                    }
                }
                val history = DeviceTestHelpers.history(instrumentation, view)
                if (history.any {
                        it.optLong("id", 0L) > beforeMaxHistory &&
                            it.optJSONObject("request")?.optString("url") == playlistUrl
                    } && queue.none { it.optString("id") == id }
                ) {
                    completed = true
                    break
                }
                Thread.sleep(250)
            }
            assertTrue("Sequential ZIP-off playlist did not complete in time", completed)
            itemId = null

            val engineCacheRoot = File(context.cacheDir, "zownload-engine")
            val leftovers = engineCacheRoot.listFiles()
                ?.filter { it.name == id || it.name.startsWith("${id}_") }
                .orEmpty()
            assertTrue("Leftover engine work files found: $leftovers", leftovers.isEmpty())
            assertFalse("Leftover data android-zip work dir exists", File(context.dataDir, "android-zip/$id").exists())
            assertFalse("Leftover files android-zip work dir exists", File(context.filesDir, "android-zip/$id").exists())

            val publishedUris = DeviceTestHelpers.findDownloadsByTitlePrefix(context, SEQUENTIAL_PREFIX)
            assertEquals("Expected 3 individual Downloads outputs", 3, publishedUris.size)
            val publishedNames = mutableSetOf<String>()
            for (uri in publishedUris) {
                context.contentResolver.query(
                    uri,
                    arrayOf(
                        MediaStore.Downloads.DISPLAY_NAME,
                        MediaStore.Downloads.MIME_TYPE,
                        MediaStore.Downloads.RELATIVE_PATH,
                        MediaStore.Downloads.IS_PENDING,
                    ),
                    null,
                    null,
                    null,
                )?.use { cursor ->
                    assertTrue("Sequential Downloads row missing", cursor.moveToFirst())
                    publishedNames += cursor.getString(0)
                    assertEquals("audio/mpeg", cursor.getString(1))
                    assertEquals("${Environment.DIRECTORY_DOWNLOADS}/", cursor.getString(2))
                    assertEquals(0, cursor.getInt(3))
                } ?: throw AssertionError("Could not query sequential Downloads row")

                val byteCount = context.contentResolver.openInputStream(uri)?.use { stream ->
                    var count = 0L
                    val buf = ByteArray(16 * 1024)
                    while (true) {
                        val n = stream.read(buf)
                        if (n < 0) break
                        count += n
                    }
                    count
                } ?: 0L
                assertTrue("Sequential output stream too small ($byteCount bytes)", byteCount > 500_000L)
            }
            assertEquals(
                setOf("seq-alpha.mp3", "seq-beta.mp3", "seq-alpha (1).mp3"),
                publishedNames,
            )
            Log.i(TAG, "SEQUENTIAL_ZIPOFF_OK item=$id files=${publishedNames.size} names=${publishedNames.sorted().joinToString(",")}")
        } finally {
            itemId?.let { id ->
                try {
                    DeviceTestHelpers.invoke(instrumentation, view, "remove_download", JSONObject().put("id", id))
                } catch (_: Throwable) {
                }
            }
            DeviceTestHelpers.deleteDownloadsByPrefix(context, SEQUENTIAL_PREFIX)
            originalSettings?.let {
                try {
                    DeviceTestHelpers.invoke(instrumentation, view, "set_settings", JSONObject().put("settings", it))
                } catch (_: Throwable) {
                }
            }
            instrumentation.runOnMainSync { activity.finish() }
        }
    }

    private fun errorNotifications(
        instrumentation: android.app.Instrumentation,
        view: android.webkit.WebView,
    ): List<JSONObject> {
        val array = JSONArray(DeviceTestHelpers.invoke(instrumentation, view, "get_error_notifications"))
        return (0 until array.length()).mapNotNull { array.optJSONObject(it) }
    }

    private fun measureDirectory(root: File): Pair<Int, Long> {
        if (!root.exists()) return 0 to 0L
        if (root.isFile) return 1 to root.length()
        var count = 0
        var bytes = 0L
        val stack = ArrayDeque<File>()
        stack.addLast(root)
        while (stack.isNotEmpty()) {
            val current = stack.removeLast()
            val children = current.listFiles() ?: continue
            for (child in children) {
                if (child.isDirectory) {
                    stack.addLast(child)
                } else if (child.isFile) {
                    count++
                    bytes += child.length()
                }
            }
        }
        return count to bytes
    }

    companion object {
        private const val TAG = "Zownload5B08"
        private const val LARGE_ZIP_PREFIX = "Zownload Gate 5B Large"
        private const val SEQUENTIAL_PREFIX = "seq-"
    }
}
