package com.kobup.app.service

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.os.Build
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume

private const val ACTION_UNINSTALLED = "com.kobup.app.action.UNINSTALLED"

class Uninstaller(private val context: Context) {

    /** Has Android ask the user to uninstall the app. False if they did not, or it failed. */
    suspend fun uninstall(packageName: String): Boolean = suspendCancellableCoroutine { cont ->
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
                if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                    IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
                        ?.let { context.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                    return
                }
                context.unregisterReceiver(this)
                if (cont.isActive) cont.resume(status == PackageInstaller.STATUS_SUCCESS)
            }
        }
        val appContext = context.applicationContext
        ContextCompat.registerReceiver(
            appContext,
            receiver,
            IntentFilter(ACTION_UNINSTALLED),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        val result = PendingIntent.getBroadcast(
            appContext,
            packageName.hashCode(),
            Intent(ACTION_UNINSTALLED).setPackage(appContext.packageName),
            mutable or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        appContext.packageManager.packageInstaller.uninstall(packageName, result.intentSender)
    }
}
