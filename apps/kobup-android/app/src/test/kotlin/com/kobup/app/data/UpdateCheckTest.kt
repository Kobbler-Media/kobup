package com.kobup.app.data

import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.InstalledVersion
import com.kobup.app.data.model.LatestVersion
import org.junit.Assert.assertEquals
import org.junit.Test

private fun item(pkg: String, versionName: String?, versionCode: Long = 1) = CatalogItem(
    id = pkg,
    slug = pkg,
    name = pkg,
    description = "",
    packageName = pkg,
    latestVersion = versionName?.let { LatestVersion(it, versionCode, "stable") },
)

private fun installed(vararg codes: Pair<String, Long>) = codes.toMap().mapValues { InstalledVersion("any", it.value) }

class UpdateCheckTest {

    @Test
    fun hasUpdateCases() {
        data class Case(val installed: Long?, val latest: Long?, val expected: Boolean)
        listOf(
            Case(installed = null, latest = 10, expected = false),
            Case(installed = 10, latest = null, expected = false),
            Case(installed = 10, latest = 10, expected = false),
            Case(installed = 10, latest = 11, expected = true),
            Case(installed = 12, latest = 11, expected = false),
        ).forEach { c ->
            val installed = c.installed?.let { InstalledVersion("any", it) }
            val latest = c.latest?.let { LatestVersion("other", it, "stable") }
            assertEquals(c.toString(), c.expected, hasUpdate(installed, latest))
        }
    }

    @Test
    fun availableUpdatesOnlyIncludesInstalledAppsBehindLatest() {
        val installed = installed("a" to 10, "b" to 20, "held" to 10)
        val catalog = listOf(item("a", "1.1", 11), item("b", "2.0", 20), item("c", "3.0", 30), item("held", "1.1", 11))

        val updates = availableUpdates(catalog, installed::get) { it == "held" }

        assertEquals(listOf("a"), updates.map { it.packageName })
    }

    @Test
    fun unnotifiedSkipsVersionsAlreadyNotified() {
        val updates = listOf(item("a", "1.1", versionCode = 11), item("b", "2.1", versionCode = 21))
        val notified = mapOf("a" to 11L, "b" to 20L)

        assertEquals(listOf("b"), unnotified(updates, notified).map { it.packageName })
    }

    @Test
    fun resolvedNotificationsCases() {
        data class Case(val notified: Long, val installed: Long?, val resolved: Boolean)
        listOf(
            Case(notified = 11, installed = 10, resolved = false),
            Case(notified = 11, installed = 11, resolved = true),
            Case(notified = 11, installed = 12, resolved = true),
            Case(notified = 11, installed = null, resolved = true),
        ).forEach { c ->
            val resolved = resolvedNotifications(mapOf("a" to c.notified)) { c.installed }
            assertEquals(c.toString(), if (c.resolved) setOf("a") else emptySet<String>(), resolved)
        }
    }

    @Test
    fun autoUpdatableOnlyIncludesUpdatesKobupInstalled() {
        val installed = installed("a" to 10, "b" to 10, "c" to 10, "d" to 20, "held" to 10)
        val kobup = "com.kobup.app"
        val installers = mapOf("a" to kobup, "b" to "com.android.shell", "d" to kobup, "held" to kobup)
        val catalog = listOf("a" to 11L, "b" to 11L, "c" to 11L, "d" to 20L, "e" to 10L, "held" to 11L)
            .map { (pkg, code) -> item(pkg, "any", code) }

        val updates = autoUpdatable(catalog, kobup, installed::get, { it == "held" }, installers::get)

        assertEquals(listOf("a"), updates.map { it.packageName })
    }
}
