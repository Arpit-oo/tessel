package dev.tessel.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Allow / Deny tapped in a request notification (works on the lock screen, no unlock). */
class DecisionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val req = intent.getStringExtra(NotifyService.EXTRA_REQ) ?: return
        val allow = when (intent.action) {
            NotifyService.ACTION_ALLOW -> true
            NotifyService.ACTION_DENY -> false
            else -> return
        }
        NotifyService.deliver(context.applicationContext, req, allow)
    }
}
