package dev.tessel.notify

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.os.Build
import android.webkit.WebView
import androidx.core.app.NotificationManagerCompat
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class StartArgs {
    /** Host base URL as the deck uses it, e.g. `http://192.168.1.5:7420`. */
    var host: String = ""
    /** This device's token. */
    var token: String = ""
}

private const val ALIAS = "notifications"

/**
 * JS side of the notify service. `start` / `stop` the background service, ask for the
 * notification permission (Android 13+), and `take_open_request`: the permission request a
 * notification opened the app for (its "Allow…" action), so the deck can show the agents screen.
 */
@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = ALIAS)])
class NotifyPlugin(private val activity: Activity) : Plugin(activity) {

    override fun load(webView: WebView) {
        takeIntent(activity.intent)
    }

    override fun onNewIntent(intent: Intent) {
        takeIntent(intent)
    }

    private fun takeIntent(intent: Intent?) {
        val req = intent?.getStringExtra(NotifyService.EXTRA_OPEN_REQUEST) ?: return
        intent.removeExtra(NotifyService.EXTRA_OPEN_REQUEST)
        openRequest = req
    }

    // While the deck is on screen it shows the cards itself: no heads-up notifications then.
    override fun onResume() {
        NotifyService.setAppVisible(activity.applicationContext, true)
    }

    override fun onPause() {
        NotifyService.setAppVisible(activity.applicationContext, false)
    }

    @Command
    fun start(invoke: Invoke) {
        val args = invoke.parseArgs(StartArgs::class.java)
        val host = args.host.trim().trimEnd('/')
        if (!(host.startsWith("http://") || host.startsWith("https://")) || args.token.isBlank()) {
            invoke.reject("host and token required")
            return
        }
        try {
            NotifyService.start(activity.applicationContext, host, args.token)
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject("could not start the notify service: ${e.message}")
        }
    }

    @Command
    fun stop(invoke: Invoke) {
        NotifyService.stop(activity.applicationContext)
        invoke.resolve()
    }

    @Command
    fun takeOpenRequest(invoke: Invoke) {
        val r = JSObject()
        r.put("req_id", openRequest)
        openRequest = null
        invoke.resolve(r)
    }

    private fun state(): String = when {
        Build.VERSION.SDK_INT < 33 ->
            if (NotificationManagerCompat.from(activity).areNotificationsEnabled()) "granted" else "denied"
        getPermissionState(ALIAS) == PermissionState.GRANTED -> "granted"
        getPermissionState(ALIAS) == PermissionState.DENIED -> "denied"
        else -> "prompt"
    }

    private fun reply(invoke: Invoke) {
        val r = JSObject()
        r.put(ALIAS, state())
        invoke.resolve(r)
    }

    @Command
    override fun checkPermissions(invoke: Invoke) = reply(invoke)

    @Command
    override fun requestPermissions(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < 33 || getPermissionState(ALIAS) == PermissionState.GRANTED) {
            reply(invoke)
        } else {
            requestPermissionForAlias(ALIAS, invoke, "permissionCallback")
        }
    }

    @PermissionCallback
    fun permissionCallback(invoke: Invoke) {
        // Granted late: the service may already hold cards it could not show.
        NotifyService.refresh(activity.applicationContext)
        reply(invoke)
    }

    companion object {
        @Volatile
        var openRequest: String? = null
    }
}
