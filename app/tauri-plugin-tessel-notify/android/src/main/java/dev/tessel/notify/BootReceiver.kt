package dev.tessel.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.content.ContextCompat

/** After a reboot or an app update, start the service again if a pairing is stored. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val ctx = context.applicationContext
        if (!NotifyService.hasConfig(ctx)) return
        try {
            ContextCompat.startForegroundService(ctx, Intent(ctx, NotifyService::class.java))
        } catch (e: Exception) {
            Log.w("TesselNotify", "could not start after ${intent.action}: ${e.message}")
        }
    }
}
