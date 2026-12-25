package com.kobup.app.data

import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.InstalledVersion
import com.kobup.app.data.model.LatestVersion

fun hasUpdate(installed: InstalledVersion?, latest: LatestVersion?): Boolean =
    installed != null && latest != null && latest.versionCode > installed.code

fun availableUpdates(
    catalog: List<CatalogItem>,
    installed: (String) -> InstalledVersion?,
    isHeld: (String) -> Boolean,
): List<CatalogItem> =
    catalog.filter { hasUpdate(installed(it.packageName), it.latestVersion) && !isHeld(it.packageName) }

fun unnotified(updates: List<CatalogItem>, notifiedVersionCodes: Map<String, Long>): List<CatalogItem> =
    updates.filter { notifiedVersionCodes[it.packageName] != it.latestVersion?.versionCode }

fun resolvedNotifications(notifiedVersionCodes: Map<String, Long>, installedVersionCode: (String) -> Long?): Set<String> =
    notifiedVersionCodes.filter { (pkg, notified) -> installedVersionCode(pkg)?.let { it >= notified } ?: true }.keys

// Android only skips the confirmation prompt for apps whose installer of record is us.
fun autoUpdatable(
    catalog: List<CatalogItem>,
    self: String,
    installed: (String) -> InstalledVersion?,
    isHeld: (String) -> Boolean,
    installerOf: (String) -> String?,
): List<CatalogItem> = availableUpdates(catalog, installed, isHeld).filter { installerOf(it.packageName) == self }
