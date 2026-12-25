package com.kobup.app.data

import com.kobup.app.data.model.AppVersion
import com.kobup.app.data.model.InstalledVersion

fun AppVersion.isSameAs(other: InstalledVersion): Boolean =
    if (versionCode != null) versionCode == other.code else versionName == other.name.substringBefore('+')

/** What going from `after` to `upTo` brings, newest first, given every version newest first. */
fun changes(versions: List<AppVersion>, after: InstalledVersion, upTo: InstalledVersion): List<AppVersion> {
    val start = versions.indexOfFirst { it.isSameAs(upTo) }
    if (start == -1) return emptyList()
    val end = versions.indexOfFirst { it.isSameAs(after) }
    val passed = if (end == -1) {
        versions.drop(start).filter { it.versionCode != null && it.versionCode > after.code }
    } else {
        versions.subList(start, maxOf(start, end))
    }
    return passed.filterIndexed { i, version -> i == 0 || !version.prerelease }
}

private val HEADING = Regex("^#{1,6}\\s+")
private val BULLET = Regex("^(\\s*)[-*+]\\s+")
private val LINK = Regex("!?\\[([^]]*)]\\([^)]*\\)")
private val COMMENT = Regex("<!--.*?-->", RegexOption.DOT_MATCHES_ALL)

/** Release notes are usually Markdown; this is how they read as plain text. */
fun plainNotes(markdown: String): String =
    markdown.replace("\r\n", "\n")
        .replace(COMMENT, "")
        .lines()
        .joinToString("\n") { line ->
            line.replace(HEADING, "")
                .replace(BULLET, "$1• ")
                .replace(LINK, "$1")
                .replace("**", "")
                .replace("`", "")
                .trimEnd()
        }
        .replace(Regex("\n{3,}"), "\n\n")
        .trim()
