package com.kobup.app.data

import com.kobup.app.data.model.AppVersion
import com.kobup.app.data.model.InstalledVersion
import org.junit.Assert.assertEquals
import org.junit.Test

private fun version(name: String, code: Long?, prerelease: Boolean = false) =
    AppVersion(id = name, versionName = name, versionCode = code, prerelease = prerelease)

private fun installed(name: String, code: Long) = InstalledVersion(name, code)

class ChangelogTest {

    // 1.3 and 1.1 are still only on GitHub, so their codes are unknown.
    private val versions = listOf(
        version("1.5-beta", null, prerelease = true),
        version("1.4", 14),
        version("1.3", null),
        version("1.3-beta", null, prerelease = true),
        version("1.2", 12),
        version("1.1", null),
    )

    @Test
    fun changesCases() {
        data class Case(val after: InstalledVersion, val upTo: InstalledVersion, val expected: List<String>)
        listOf(
            Case(installed("1.2", 12), installed("1.4", 14), listOf("1.4", "1.3")),
            Case(installed("1.1+abc", 11), installed("1.4", 14), listOf("1.4", "1.3", "1.2")),
            Case(installed("1.1", 11), installed("1.2", 12), listOf("1.2")),
            Case(installed("1.4", 14), installed("1.4", 14), emptyList()),
            // Too old to be listed: only what is certain to be newer.
            Case(installed("0.9", 9), installed("1.4", 14), listOf("1.4", "1.2")),
            Case(installed("1.2", 12), installed("9.9", 99), emptyList()),
            Case(installed("1.4", 14), installed("1.5-beta", 15), listOf("1.5-beta")),
        ).forEach { c ->
            assertEquals(c.toString(), c.expected, changes(versions, c.after, c.upTo).map { it.versionName })
        }
    }

    @Test
    fun plainNotesCases() {
        listOf(
            "## What's Changed\r\n* **Fix** the `crash`\r\n" to "What's Changed\n• Fix the crash",
            "- one\n  - two" to "• one\n  • two",
            "See [the docs](https://a.b/c) and ![shot](x.png)" to "See the docs and shot",
            "<!-- hidden\n -->shown\n\n\n\nend" to "shown\n\nend",
            "snake_case * 2" to "snake_case * 2",
        ).forEach { (markdown, expected) -> assertEquals(expected, plainNotes(markdown)) }
    }
}
