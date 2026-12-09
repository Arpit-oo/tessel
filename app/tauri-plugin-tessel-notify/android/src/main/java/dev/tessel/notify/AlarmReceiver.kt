package dev.tessel.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Allow-while-idle alarms (reconnect retry, watchdog probe): they fire even while the tablet sleeps. */
class AlarmReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val action = intent.action ?: return
        val s = NotifyService.instance ?: return
        // The CPU is only guaranteed awake inside onReceive: take the wake lock before handing off.
        s.holdWake()
        val pending = goAsync()
        android.os.Handler(android.os.Looper.getMainLooper()).post {
            try {
                s.onAlarm(action)
            } finally {
                pending.finish()
            }
        }
    }
}
