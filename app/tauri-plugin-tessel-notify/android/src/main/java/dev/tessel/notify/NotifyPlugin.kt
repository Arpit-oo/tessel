package dev.tessel.notify

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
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
    /** M2c: base64url SHA-256 of the PC's key; then `host` is `https://<ip>:<tls port>`. */
    var pin: String = ""
    /** M2c: the PC's instance id, for the service's own mDNS re-find. */
    var id: String = ""
}

@InvokeArg
class BtStartArgs {
    /** The PC's Bluetooth address (from `bt_devices`). */
    var address: String = ""
    var name: String = ""
}

@InvokeArg
class MulticastArgs {
    var on: Boolean = false
}

private const val ALIAS = "notifications"
private const val BT_ALIAS = "bluetooth"

/**
 * JS side of the notify service. `start` / `stop` the background service, ask for the
 * notification permission (Android 13+), and `take_open_request`: the permission request a
 * notification opened the app for (its "Allow…" action), so the deck can show the agents screen.
 */
@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = ALIAS),
        Permission(strings = [Manifest.permission.BLUETOOTH_CONNECT], alias = BT_ALIAS),
    ],
)
class NotifyPlugin(private val activity: Activity) : Plugin(activity) {

    override fun load(webView: WebView) {
        takeIntent(activity.intent)
        BtLink.resume(activity.applicationContext)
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
        val pin = args.pin.trim()
        if (!NotifyService.transportOk(host, pin)) {
            invoke.reject("a pinned host must be https:// with a valid pin, and https:// needs a pin")
            return
        }
        try {
            NotifyService.start(activity.applicationContext, host, args.token, pin, args.id.trim())
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject("could not start the notify service: ${e.message}")
        }
    }

    /**
     * Rust only (the app's relay): hold the Wi-Fi MulticastLock while it browses mDNS for the PC,
     * release it after. Android drops multicast replies without it.
     */
    @Command
    fun multicast(invoke: Invoke) {
        val args = invoke.parseArgs(MulticastArgs::class.java)
        try {
            val lock = multicastLock ?: (activity.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager)
                .createMulticastLock("tessel-mdns")
                .apply { setReferenceCounted(false) }
                .also { multicastLock = it }
            if (args.on) lock.acquire() else if (lock.isHeld) lock.release()
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject("multicast lock: ${e.message}")
        }
    }

    private var multicastLock: WifiManager.MulticastLock? = null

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

    // ── Bluetooth link (BtLink) ─────────────────────────────────────────────────────────────

    private fun btPermState(): String = when {
        Build.VERSION.SDK_INT < 31 -> "granted"
        getPermissionState(BT_ALIAS) == PermissionState.GRANTED -> "granted"
        getPermissionState(BT_ALIAS) == PermissionState.DENIED -> "denied"
        else -> "prompt"
    }

    private fun btPermReply(invoke: Invoke) {
        val r = JSObject()
        r.put("state", btPermState())
        invoke.resolve(r)
    }

    /** Ask for "Nearby devices" (Android 12+) if needed; resolves `{state}`. */
    @Command
    fun btPermission(invoke: Invoke) {
        if (btPermState() == "granted") btPermReply(invoke)
        else requestPermissionForAlias(BT_ALIAS, invoke, "btPermissionCallback")
    }

    @PermissionCallback
    fun btPermissionCallback(invoke: Invoke) {
        if (btPermState() == "granted") BtLink.resume(activity.applicationContext)
        btPermReply(invoke)
    }

    /** Paired Bluetooth devices: `{devices: [{name, address}]}`. */
    @Command
    fun btDevices(invoke: Invoke) {
        if (!BtLink.hasPermission(activity)) {
            invoke.reject("Bluetooth permission is off")
            return
        }
        val list = app.tauri.plugin.JSArray()
        try {
            for (d in BtLink.bonded(activity)) {
                val o = JSObject()
                o.put("name", d.name)
                o.put("address", d.address)
                o.put("computer", d.computer)
                list.put(o)
            }
        } catch (e: Exception) {
            invoke.reject("could not list Bluetooth devices: ${e.message}")
            return
        }
        val r = JSObject()
        r.put("devices", list)
        invoke.resolve(r)
    }

    @Command
    fun btStart(invoke: Invoke) {
        val args = invoke.parseArgs(BtStartArgs::class.java)
        val address = args.address.trim().uppercase()
        if (!Regex("^([0-9A-F]{2}:){5}[0-9A-F]{2}$").matches(address)) {
            invoke.reject("bad Bluetooth address")
            return
        }
        BtLink.start(activity.applicationContext, address, args.name.trim().ifEmpty { null })
        btStatus(invoke)
    }

    @Command
    fun btStop(invoke: Invoke) {
        BtLink.stop(activity.applicationContext)
        invoke.resolve()
    }

    /** `{state, address, name, error, port_busy}`; state is `off` when no PC is saved. */
    @Command
    fun btStatus(invoke: Invoke) {
        val ctx = activity.applicationContext
        val r = JSObject()
        val address = BtLink.savedAddress(ctx)
        r.put("state", if (address == null) "off" else BtLink.state)
        r.put("address", address)
        r.put("name", BtLink.savedName(ctx))
        r.put("error", BtLink.lastError)
        r.put("port_busy", BtLink.portBusy)
        invoke.resolve(r)
    }

    companion object {
        @Volatile
        var openRequest: String? = null
    }
}
