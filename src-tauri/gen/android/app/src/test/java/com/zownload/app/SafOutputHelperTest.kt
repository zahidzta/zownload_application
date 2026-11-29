// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SafOutputHelperTest {
    @Test
    fun detectsSafUrisSeparatelyFromMediaStore() {
        assertTrue(isSafUri("content://com.android.externalstorage.documents/tree/primary%3AMusic"))
        assertTrue(isSafUri("content://com.android.externalstorage.documents/tree/primary%3AMusic/document/primary%3AMusic%2Fplaylist.zip.part"))
        assertFalse(isSafUri("content://media/external/downloads/42"))
        assertFalse(isSafUri("/sdcard/Download/song.mp3"))
        assertFalse(isSafUri(null))
    }

    @Test
    fun resolvesPrimaryExternalFilePathForMediaScanning() {
        assertEquals(
            "/storage/emulated/0/Music/ZownloadTest/Song.mp3",
            resolvePrimaryExternalFilePath(
                "content://com.android.externalstorage.documents/tree/primary%3AMusic%2FZownloadTest",
                "Song.mp3",
            ),
        )
        assertEquals(
            "/storage/emulated/0/RootSong.mp3",
            resolvePrimaryExternalFilePath(
                "content://com.android.externalstorage.documents/tree/primary%3A",
                "RootSong.mp3",
            ),
        )
        assertEquals(
            "/storage/emulated/0/Music/Mix+2026/Track.mp3",
            resolvePrimaryExternalFilePath(
                "content://com.android.externalstorage.documents/tree/primary%3AMusic%2FMix+2026",
                "Track.mp3",
            ),
        )
        assertNull(
            resolvePrimaryExternalFilePath(
                "content://com.android.externalstorage.documents/tree/1234-5678%3AMusic",
                "Song.mp3",
            ),
        )
        assertNull(
            resolvePrimaryExternalFilePath(
                "content://com.android.providers.downloads.documents/tree/downloads",
                "Song.mp3",
            ),
        )
    }
}
