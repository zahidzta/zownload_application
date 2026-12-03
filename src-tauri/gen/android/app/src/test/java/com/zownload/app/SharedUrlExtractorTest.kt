// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SharedUrlExtractorTest {
    @Test
    fun extractsUrlsFromPlainAndWrappedShareText() {
        assertEquals(
            "https://youtu.be/uW13KuRrg1g",
            extractSharedUrl("https://youtu.be/uW13KuRrg1g"),
        )
        assertEquals(
            "https://youtu.be/uW13KuRrg1g?si=abc",
            extractSharedUrl("Mira este video https://youtu.be/uW13KuRrg1g?si=abc."),
        )
        assertEquals(
            "https://www.youtube.com/watch?v=abc_(1)",
            extractSharedUrl("(https://www.youtube.com/watch?v=abc_(1))!"),
        )
        assertNull(extractSharedUrl("Solo texto sin enlace"))
        assertNull(extractSharedUrl("   "))
        assertNull(extractSharedUrl(null))
    }
}
