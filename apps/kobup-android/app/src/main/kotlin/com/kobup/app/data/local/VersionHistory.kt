package com.kobup.app.data.local

import android.content.Context
import androidx.core.content.edit
import com.kobup.app.data.model.InstalledVersion

/** What Kobup remembers about the versions it installed, readable without suspending. */
class VersionHistory(context: Context) {

    private val prefs = context.getSharedPreferences("kobup_versions", Context.MODE_PRIVATE)

    fun recordInstall(packageName: String, from: InstalledVersion?, to: Long, hold: Boolean) = prefs.edit {
        if (hold) putLong("held:$packageName", to) else remove("held:$packageName")
        if (from?.code == to) return@edit
        if (from != null && from.code < to) {
            putLong("previousCode:$packageName", from.code)
            putString("previousName:$packageName", from.name)
        } else {
            remove("previousCode:$packageName")
            remove("previousName:$packageName")
        }
    }

    /** Whether the user picked this older version, so updates must not replace it unasked. */
    fun isHeld(packageName: String, installed: InstalledVersion?): Boolean =
        installed != null && prefs.getLong("held:$packageName", -1) == installed.code

    /** The version the last update replaced. */
    fun previous(packageName: String): InstalledVersion? {
        val name = prefs.getString("previousName:$packageName", null) ?: return null
        return InstalledVersion(name, prefs.getLong("previousCode:$packageName", -1))
    }
}
