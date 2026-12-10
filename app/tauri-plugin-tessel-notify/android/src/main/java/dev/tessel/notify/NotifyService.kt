package dev.tessel.notify

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.net.Uri
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import okhttp3.Call
import okhttp3.Callback
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONObject
import java.io.IOException
import java.net.Inet4Address
import java.util.concurrent.TimeUnit

/** One waiting permission request, as the host's `permissions` message lists it. */
private data class Card(
    val reqId: String,
    val project: String,
    val tool: String,
    val summary: String,
    /** Allow needs the deck's explicit confirm (a hold, or the summary was cut). */
    val needsConfirm: Boolean,
)

/**
 * Foreground service holding a notify-role WebSocket to the Tessel host
 * (`/ws?token=…&role=notify`). Every `permissions` message is the full list of waiting requests:
 * new ones become heads-up notifications with Allow / Deny, missing ones (answered on the deck or
 * in the terminal, or timed out) are cancelled. Allow from the notification only for tools the
 * deck allows with one tap; for the rest (Bash etc.) "Allow…" opens the app on the card.
 *
 * Battery and sleep: while connected, the host pings (OkHttp answers) and OkHttp pings every 25 s
 * while the CPU is awake. Because timers stop while the CPU sleeps, an allow-while-idle alarm
 * wakes the service every few minutes (Doze: at most every ~9 min) and sends an app-level `ping`.
 * No `pong` within a few seconds means the socket is dead, and the service reconnects. Retries
 * after a drop also use allow-while-idle alarms. A short partial wake lock is held only during the
 * probe or reconnect attempt, and is released when it ends (or by its timeout).
 *
 * The service tells the host whether it can show request notifications (permission and channel),
 * on connect and on every change, so a device that cannot show them never holds a hook.
 */
class NotifyService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private var clientCache: Pair<String, OkHttpClient>? = null

    /**
     * The HTTP client for the current pin: with one (M2c, `wss://`) it trusts only the PC's key
     * ([PinnedTrustManager]); without one (paired before M2c, or USB) it is plain `ws://` as before.
     */
    private fun client(): OkHttpClient? {
        val p = pin ?: ""
        clientCache?.let { (cached, c) -> if (cached == p) return c }
        val b = OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS) // handshake; OkHttp clears it once the socket is open
            .pingInterval(25, TimeUnit.SECONDS) // under the host's 45 s silence window
        if (p.isNotEmpty()) {
            val key = PinnedTrustManager.decodePin(p) ?: return null
            val tm = PinnedTrustManager(key)
            // The pin is the identity; the PC's address is not in its (self-signed) certificate.
            b.sslSocketFactory(PinnedTrustManager.socketFactory(tm), tm).hostnameVerifier { _, _ -> true }
        }
        val c = b.build()
        clientCache = p to c
        return c
    }
    private var host: String? = null
    private var token: String? = null
    /** base64url SHA-256 of the PC's key; set ⇔ the host is `https://`. */
    private var pin: String? = null
    /** The PC's instance id (mDNS TXT `id`), for [Refind]. */
    private var hostId: String? = null
    /** Connection attempts that failed in a row; reset when a socket opens. */
    private var failures = 0
    private var refinding: Refind? = null
    private var lastRefindAt = 0L
    private var socket: WebSocket? = null
    private var open = false
    private var backoffMs = MIN_BACKOFF_MS
    private var reconnectPending = false
    private val cards = LinkedHashMap<String, Card>()
    /** Notification id per request id (stable while the card lives). */
    private val ids = HashMap<String, Int>()
    private var nextId = 100
    /** Decisions tapped while the socket was down; sent on (re)connect. */
    private val queued = LinkedHashMap<String, Boolean>()
    private var netCallback: ConnectivityManager.NetworkCallback? = null
    private var currentNet: Network? = null
    /** The `can_show` the host last heard from this connection. */
    private var reportedCanShow: Boolean? = null
    /** A watchdog `ping` is out; cleared by any message from the host. */
    private var probing = false
    private val wake: PowerManager.WakeLock by lazy {
        (getSystemService(POWER_SERVICE) as PowerManager)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tessel:notify-reconnect")
            .apply { setReferenceCounted(false) }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        instance = this
        channels(this)
        watchNetwork()
        // Paired over Bluetooth: bring the link up (it carries this service's socket too).
        BtLink.resume(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        try {
            goForeground(open)
        } catch (e: Exception) {
            // Android 12+ refuses a foreground start from the background in some cases (e.g. a
            // sticky restart); the app starts the service again when it is next opened.
            Log.w(TAG, "cannot run in the foreground now: ${e.message}")
            stopSelf()
            return START_NOT_STICKY
        }
        val prefs = getSharedPreferences(PREFS, MODE_PRIVATE)
        val h = prefs.getString(KEY_HOST, null)
        val t = prefs.getString(KEY_TOKEN, null)
        val p = prefs.getString(KEY_PIN, null)?.takeIf { it.isNotEmpty() }
        hostId = prefs.getString(KEY_ID, null)?.takeIf { it.isNotEmpty() }
        if (h == null || t == null || !transportOk(h, p)) {
            stopEverything()
            return START_NOT_STICKY
        }
        if (h != host || t != token || p != pin) {
            host = h
            token = t
            pin = p
            failures = 0
            refinding?.finish(null)
            reconnectNow()
        } else if (socket == null) {
            reconnectNow()
        }
        when (intent?.action) {
            ACTION_DECIDE -> {
                val req = intent.getStringExtra(EXTRA_REQ)
                if (req != null) decide(req, intent.getBooleanExtra(EXTRA_ALLOW, false))
            }
            ACTION_REFRESH -> render()
        }
        scheduleAlarm(ACTION_WATCHDOG, WATCHDOG_MS)
        return START_STICKY
    }

    override fun onDestroy() {
        instance = null
        refinding?.finish(null)
        main.removeCallbacksAndMessages(null)
        cancelAlarm(ACTION_WATCHDOG)
        cancelAlarm(ACTION_RECONNECT)
        releaseWake()
        netCallback?.let {
            try {
                (getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager).unregisterNetworkCallback(it)
            } catch (_: Exception) {}
        }
        socket?.cancel()
        socket = null
        cancelAllCards()
        super.onDestroy()
    }

    // ── connection ──────────────────────────────────────────────────────────────────────────

    private fun wsUrl(): String? {
        val h = host ?: return null
        val t = token ?: return null
        if (!transportOk(h, pin)) return null
        val base = when {
            h.startsWith("https://") -> "wss://" + h.removePrefix("https://")
            h.startsWith("http://") -> "ws://" + h.removePrefix("http://")
            else -> return null
        }
        reportedCanShow = canShow()
        val cs = if (reportedCanShow == true) 1 else 0
        return "$base/ws?token=${java.net.URLEncoder.encode(t, "UTF-8")}&role=notify&can_show=$cs"
    }

    /** Request notifications can be shown: app notifications on and the requests channel not blocked. */
    private fun canShow(): Boolean {
        val nm = NotificationManagerCompat.from(this)
        if (!nm.areNotificationsEnabled()) return false
        if (Build.VERSION.SDK_INT >= 26) {
            val ch = getSystemService(NotificationManager::class.java).getNotificationChannel(CHANNEL_REQUESTS)
            if (ch != null && ch.importance == NotificationManager.IMPORTANCE_NONE) return false
        }
        return true
    }

    /** Tell the host if the ability to show requests changed since it last heard. */
    private fun reportCanShow() {
        val c = canShow()
        if (!open || reportedCanShow == c) return
        if (socket?.send(JSONObject().put("t", "notify_state").put("can_show", c).toString()) == true) {
            reportedCanShow = c
        }
    }

    // ── sleep-proof timers ────────────────────────────────────────────────────────────────────

    /** Keep the CPU up for one reconnect or probe; released when it ends, or by the timeout. */
    fun holdWake() {
        try { wake.acquire(WAKE_MS) } catch (_: Exception) {}
    }

    private fun releaseWake() {
        try { if (wake.isHeld) wake.release() } catch (_: Exception) {}
    }

    private fun alarmIntent(action: String): PendingIntent =
        PendingIntent.getBroadcast(
            this, action.hashCode(), Intent(this, AlarmReceiver::class.java).setAction(action),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    private fun scheduleAlarm(action: String, delayMs: Long) {
        val am = getSystemService(ALARM_SERVICE) as AlarmManager
        val at = SystemClock.elapsedRealtime() + delayMs
        try {
            if (Build.VERSION.SDK_INT >= 23) am.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, alarmIntent(action))
            else am.set(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, alarmIntent(action))
        } catch (e: Exception) {
            Log.w(TAG, "alarm refused: ${e.message}")
        }
    }

    private fun cancelAlarm(action: String) {
        try { (getSystemService(ALARM_SERVICE) as AlarmManager).cancel(alarmIntent(action)) } catch (_: Exception) {}
    }

    /** From [AlarmReceiver] (the wake lock is already held). */
    fun onAlarm(action: String) {
        when (action) {
            ACTION_RECONNECT -> {
                reconnectPending = false
                main.removeCallbacks(reconnectTask)
                if (socket == null) connect() else releaseWake() // already connecting or open
            }
            ACTION_WATCHDOG -> {
                scheduleAlarm(ACTION_WATCHDOG, WATCHDOG_MS)
                reportCanShow()
                val s = socket
                if (s == null) { connect(); return }
                if (!open) { releaseWake(); return }
                probing = true
                if (!s.send("""{"t":"ping"}""")) { reconnectNow(); return }
                main.postDelayed(probeTimeout, PROBE_MS)
            }
        }
    }

    private val probeTimeout = Runnable {
        if (probing) {
            Log.i(TAG, "no pong: reconnecting")
            probing = false
            reconnectNow()
        }
    }

    private fun reconnectNow() {
        socket?.cancel()
        socket = null
        open = false
        reconnectPending = false
        main.removeCallbacks(reconnectTask)
        connect()
    }

    private val reconnectTask = Runnable {
        reconnectPending = false
        if (socket == null) connect()
    }

    private fun scheduleReconnect() {
        if (reconnectPending || instance !== this) return
        reconnectPending = true
        // Both: the handler while the CPU is awake, the alarm if it sleeps (Doze may defer it).
        main.postDelayed(reconnectTask, backoffMs)
        scheduleAlarm(ACTION_RECONNECT, backoffMs)
        backoffMs = (backoffMs * 2).coerceAtMost(MAX_BACKOFF_MS)
    }

    private fun connect() {
        val url = wsUrl() ?: return
        val c = client() ?: return
        updateOngoing(false)
        val req = Request.Builder().url(url).build()
        socket = c.newWebSocket(req, Listener())
    }

    private inner class Listener : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) = main.post {
            if (socket !== webSocket) return@post
            try {
                open = true
                failures = 0
                backoffMs = MIN_BACKOFF_MS
                cancelAlarm(ACTION_RECONNECT)
                updateOngoing(true)
                for ((req, allow) in queued) send(req, allow)
                queued.clear()
                reportCanShow()
            } finally {
                releaseWake()
            }
        }.let {}

        override fun onMessage(webSocket: WebSocket, text: String) = main.post {
            if (socket !== webSocket) return@post
            if (probing) {
                probing = false
                main.removeCallbacks(probeTimeout)
                releaseWake()
            }
            onText(text)
        }.let {}

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) = main.post {
            dropped(webSocket)
        }.let {}

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            webSocket.close(1000, null)
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = main.post {
            if (socket !== webSocket) return@post
            if (response?.code == 401) {
                // The token was revoked (unpaired on the PC): nothing to reconnect to.
                Log.i(TAG, "token rejected; stopping")
                clearConfig(this@NotifyService)
                stopEverything()
                return@post
            }
            Log.i(TAG, "socket failed: ${t.message}")
            dropped(webSocket)
            failures++
            maybeRefind()
        }.let {}
    }

    private fun dropped(ws: WebSocket) {
        if (socket !== ws) return
        try {
            socket = null
            open = false
            probing = false
            main.removeCallbacks(probeTimeout)
            updateOngoing(false)
            scheduleReconnect()
        } finally {
            releaseWake()
        }
    }

    private fun watchNetwork() {
        val cm = getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                main.post {
                    val first = currentNet == null
                    val changed = network != currentNet
                    currentNet = network
                    // A new default network: the old socket may be bound to the old one even if it
                    // looks open. The first callback (at registration) only counts if we are down.
                    if ((changed && !first) || !open) {
                        holdWake()
                        reconnectNow()
                    }
                }
            }

            override fun onLost(network: Network) {
                main.post {
                    if (network != currentNet) return@post
                    currentNet = null
                    val s = socket ?: return@post
                    Log.i(TAG, "network lost")
                    s.cancel()
                    dropped(s)
                }
            }
        }
        try {
            cm.registerDefaultNetworkCallback(cb)
            netCallback = cb
        } catch (e: Exception) {
            Log.w(TAG, "no network callback: ${e.message}")
        }
    }

    // ── messages ────────────────────────────────────────────────────────────────────────────

    private fun onText(text: String) {
        val msg = try { JSONObject(text) } catch (_: Exception) { return }
        if (msg.optString("t") != "permissions") return
        val list = msg.optJSONArray("pending") ?: return
        val now = LinkedHashMap<String, Card>()
        for (i in 0 until list.length()) {
            val p = list.optJSONObject(i) ?: continue
            if (p.optString("state", "pending") != "pending") continue
            val id = p.optString("req_id")
            if (id.isEmpty()) continue
            now[id] = Card(
                reqId = id,
                project = p.optString("project"),
                tool = p.optString("tool", "?"),
                summary = p.optString("summary"),
                needsConfirm = p.optBoolean("needs_hold", true) || p.optBoolean("truncated", false),
            )
        }
        for (gone in cards.keys - now.keys) cancelCard(gone)
        cards.clear()
        cards.putAll(now)
        reportCanShow()
        render()
    }

    private fun send(req: String, allow: Boolean) {
        val o = JSONObject().put("t", "agent_decision").put("req_id", req).put("allow", allow)
        socket?.send(o.toString())
    }

    /** A tap on Deny / Allow in a notification. */
    fun decide(req: String, allow: Boolean) {
        val card = cards[req]
        if (allow && (card == null || card.needsConfirm)) return // never allow what was not shown as one-tap
        if (open) send(req, allow) else {
            queued[req] = allow
            if (socket == null) reconnectNow()
        }
        // Gone at once; the host's next list confirms (a lost answer reappears from it).
        cards.remove(req)
        cancelCard(req)
    }

    // ── notifications ───────────────────────────────────────────────────────────────────────

    private fun render() {
        reportCanShow()
        val nm = NotificationManagerCompat.from(this)
        if (appVisible) {
            for (id in cards.keys) cancelCard(id)
            return
        }
        if (!nm.areNotificationsEnabled()) return
        for (card in cards.values) {
            if (ids.containsKey(card.reqId)) continue
            val nid = nextId++
            ids[card.reqId] = nid
            try {
                nm.notify(nid, requestNotification(card))
            } catch (e: SecurityException) {
                Log.w(TAG, "notify refused: ${e.message}")
            }
        }
    }

    private fun cancelCard(req: String) {
        val nid = ids.remove(req) ?: return
        NotificationManagerCompat.from(this).cancel(nid)
    }

    private fun cancelAllCards() {
        for (req in ids.keys.toList()) cancelCard(req)
    }

    private fun openAppIntent(req: String?): PendingIntent? {
        val launch = packageManager.getLaunchIntentForPackage(packageName) ?: return null
        launch.flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
        if (req != null) {
            launch.putExtra(EXTRA_OPEN_REQUEST, req)
            launch.data = Uri.parse("tessel-notify://open/" + Uri.encode(req)) // unique per request
        }
        return PendingIntent.getActivity(
            this, 0, launch,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun decisionIntent(req: String, allow: Boolean): PendingIntent {
        val i = Intent(this, DecisionReceiver::class.java)
            .setAction(if (allow) ACTION_ALLOW else ACTION_DENY)
            .putExtra(EXTRA_REQ, req)
            .putExtra(EXTRA_ALLOW, allow)
            .setData(Uri.parse("tessel-notify://decide/" + Uri.encode(req) + "/" + allow)) // unique per request
        return PendingIntent.getBroadcast(
            this, 0, i,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun requestNotification(c: Card): Notification {
        val title = if (c.project.isNotEmpty()) "${c.tool} · ${c.project}" else c.tool
        val open = openAppIntent(c.reqId)
        val b = NotificationCompat.Builder(this, CHANNEL_REQUESTS)
            .setSmallIcon(R.drawable.tessel_notify_icon)
            .setContentTitle("Claude wants to run $title")
            .setContentText(c.summary)
            .setStyle(NotificationCompat.BigTextStyle().bigText(c.summary))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setOnlyAlertOnce(true)
            .setAutoCancel(true)
            // The host gives up after 20 s; this clears it even if the "resolved" message is lost.
            .setTimeoutAfter(REQUEST_TIMEOUT_MS)
            .setContentIntent(open)
            .addAction(0, "Deny", decisionIntent(c.reqId, false))
        if (c.needsConfirm) {
            // Bash and other hold-to-allow tools: confirm on the deck (opens the app, after unlock).
            b.addAction(0, "Allow…", open)
        } else {
            b.addAction(0, "Allow", decisionIntent(c.reqId, true))
        }
        return b.build()
    }

    private fun ongoing(connected: Boolean): Notification =
        NotificationCompat.Builder(this, CHANNEL_SERVICE)
            .setSmallIcon(R.drawable.tessel_notify_icon)
            .setContentTitle(if (connected) "Tessel connected" else "Tessel reconnecting…")
            .setContentText("Claude permission requests show here when the deck is not open.")
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setOngoing(true)
            .setShowWhen(false)
            .setContentIntent(openAppIntent(null))
            .build()

    private var shownConnected: Boolean? = null

    private fun goForeground(connected: Boolean) {
        val n = ongoing(connected)
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(ONGOING_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING)
        } else {
            startForeground(ONGOING_ID, n)
        }
        shownConnected = connected
    }

    private fun updateOngoing(connected: Boolean) {
        if (shownConnected == connected) return
        shownConnected = connected
        try {
            NotificationManagerCompat.from(this).notify(ONGOING_ID, ongoing(connected))
        } catch (_: SecurityException) {}
    }

    // ── mDNS re-find (M2c) ──────────────────────────────────────────────────────────────────

    /**
     * After [REFIND_AFTER_FAILURES] failed connects in a row, look for the PC on the LAN: it may
     * have a new address (DHCP) while the app, whose relay would normally find it and tell us, is
     * not running. Pinned pairings with a known id only; at most once per [REFIND_INTERVAL_MS],
     * for at most [REFIND_MS], so a PC that is simply off costs little battery.
     */
    private fun maybeRefind() {
        if (failures < REFIND_AFTER_FAILURES || refinding != null) return
        val id = hostId ?: return
        val t = token ?: return
        if (pin == null) return
        val now = SystemClock.elapsedRealtime()
        if (lastRefindAt != 0L && now - lastRefindAt < REFIND_INTERVAL_MS) return
        lastRefindAt = now
        // Assign before start(): a synchronous failure in start() calls finish(), which clears
        // `refinding` only if it is this instance.
        val r = Refind(id, t)
        refinding = r
        r.start()
    }

    /** The PC answered at `url` with the pinned key: use it from now on. */
    private fun moveTo(url: String) {
        Log.i(TAG, "PC found again by mDNS")
        getSharedPreferences(PREFS, MODE_PRIVATE).edit().putString(KEY_HOST, url).apply()
        host = url
        failures = 0
        backoffMs = MIN_BACKOFF_MS
        reconnectNow()
    }

    /**
     * One NsdManager browse for `_tessel._tcp`. A service counts only if its TXT `id` is the paired
     * id; it is then probed over TLS with the pinned client (any HTTP answer proves the key, a
     * different key fails the handshake and the candidate is skipped). Holds a MulticastLock and a
     * wake lock only while running; [finish] releases both on every path. Main thread only.
     */
    private inner class Refind(private val id: String, private val tok: String) {
        private val nsd = getSystemService(NSD_SERVICE) as NsdManager
        private val lock: WifiManager.MulticastLock? = try {
            (applicationContext.getSystemService(WIFI_SERVICE) as WifiManager)
                .createMulticastLock("tessel-notify-mdns").apply { setReferenceCounted(false) }
        } catch (_: Exception) {
            null
        }
        private val queue = ArrayDeque<NsdServiceInfo>()
        private val tried = HashSet<String>()
        private var busy = false
        private var done = false
        private val timeout = Runnable { finish(null) }

        private val discovery = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(serviceType: String) {}
            override fun onDiscoveryStopped(serviceType: String) {}
            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                main.post { finish(null) }
            }
            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
            override fun onServiceFound(info: NsdServiceInfo) {
                main.post {
                    if (done) return@post
                    queue.addLast(info)
                    next()
                }
            }
            override fun onServiceLost(info: NsdServiceInfo) {}
        }

        fun start() {
            holdWake()
            try { lock?.acquire() } catch (_: Exception) {}
            main.postDelayed(timeout, REFIND_MS)
            try {
                nsd.discoverServices(NSD_TYPE, NsdManager.PROTOCOL_DNS_SD, discovery)
            } catch (e: Exception) {
                Log.w(TAG, "mDNS browse failed: ${e.message}")
                finish(null)
            }
        }

        /** Resolve (and probe) one service at a time: older Android refuses parallel resolves. */
        private fun next() {
            if (done || busy) return
            val info = queue.removeFirstOrNull() ?: return
            busy = true
            try {
                @Suppress("DEPRECATION")
                nsd.resolveService(info, object : NsdManager.ResolveListener {
                    override fun onResolveFailed(i: NsdServiceInfo, errorCode: Int) {
                        main.post { busy = false; next() }
                    }
                    override fun onServiceResolved(i: NsdServiceInfo) {
                        main.post { busy = false; check(i) }
                    }
                })
            } catch (_: Exception) {
                busy = false
                main.post { next() }
            }
        }

        private fun check(info: NsdServiceInfo) {
            if (done) return
            val attrs = info.attributes
            val gotId = attrs["id"]?.let { String(it, Charsets.UTF_8) }
            val port = attrs["tls"]?.let { String(it, Charsets.UTF_8).toIntOrNull() }
            @Suppress("DEPRECATION")
            val addr = info.host as? Inet4Address
            if (gotId != id || port == null || port !in 1..65535 || addr == null) {
                next() // another Tessel host, or not a TLS one
                return
            }
            val url = "https://${addr.hostAddress}:$port"
            if (!tried.add(url)) { next(); return }
            val c = client() ?: run { finish(null); return }
            val req = Request.Builder()
                .url("$url/api/whoami?token=${java.net.URLEncoder.encode(tok, "UTF-8")}")
                .build()
            busy = true
            c.newCall(req).enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    // Includes a different key: the pinned trust manager fails the handshake.
                    main.post { busy = false; next() }
                }
                override fun onResponse(call: Call, response: Response) {
                    response.close() // any answer over the pinned TLS proves the key
                    main.post { busy = false; finish(url) }
                }
            })
        }

        fun finish(found: String?) {
            if (done) return
            done = true
            main.removeCallbacks(timeout)
            try { nsd.stopServiceDiscovery(discovery) } catch (_: Exception) {}
            try { if (lock?.isHeld == true) lock.release() } catch (_: Exception) {}
            if (refinding === this) refinding = null
            if (found != null && instance === this@NotifyService) moveTo(found) else releaseWake()
        }
    }

    private fun stopEverything() {
        refinding?.finish(null)
        cancelAlarm(ACTION_WATCHDOG)
        cancelAlarm(ACTION_RECONNECT)
        releaseWake()
        socket?.cancel()
        socket = null
        open = false
        cancelAllCards()
        cards.clear()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    companion object {
        private const val TAG = "TesselNotify"
        private const val PREFS = "tessel.notify"
        private const val KEY_HOST = "host"
        private const val KEY_TOKEN = "token"
        private const val KEY_PIN = "pin"
        private const val KEY_ID = "id"
        private const val NSD_TYPE = "_tessel._tcp"
        private const val REFIND_AFTER_FAILURES = 3
        private const val REFIND_INTERVAL_MS = 5 * 60_000L
        private const val REFIND_MS = 15_000L
        const val CHANNEL_SERVICE = "tessel.service"
        const val CHANNEL_REQUESTS = "tessel.requests"
        const val ACTION_DECIDE = "dev.tessel.notify.DECIDE"
        const val ACTION_REFRESH = "dev.tessel.notify.REFRESH"
        const val ACTION_ALLOW = "dev.tessel.notify.ALLOW"
        const val ACTION_DENY = "dev.tessel.notify.DENY"
        const val EXTRA_REQ = "req_id"
        const val EXTRA_ALLOW = "allow"
        const val EXTRA_OPEN_REQUEST = "dev.tessel.notify.OPEN_REQUEST"
        const val ACTION_RECONNECT = "dev.tessel.notify.RECONNECT"
        const val ACTION_WATCHDOG = "dev.tessel.notify.WATCHDOG"
        private const val WATCHDOG_MS = 5 * 60_000L
        private const val PROBE_MS = 8_000L
        private const val WAKE_MS = 15_000L
        private const val ONGOING_ID = 1
        private const val MIN_BACKOFF_MS = 1_000L
        private const val MAX_BACKOFF_MS = 30_000L
        private const val REQUEST_TIMEOUT_MS = 25_000L

        @Volatile
        var instance: NotifyService? = null

        /** The deck activity is resumed (it shows the cards itself). */
        @Volatile
        var appVisible = false

        fun channels(ctx: Context) {
            if (Build.VERSION.SDK_INT < 26) return
            val nm = ctx.getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_SERVICE, "Connection", NotificationManager.IMPORTANCE_MIN).apply {
                    description = "Shown while Tessel listens for Claude permission requests."
                    setShowBadge(false)
                },
            )
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_REQUESTS, "Permission requests", NotificationManager.IMPORTANCE_HIGH).apply {
                    description = "Claude Code asks to run a tool: Allow or Deny."
                    lockscreenVisibility = Notification.VISIBILITY_PUBLIC
                    enableVibration(true)
                },
            )
        }

        /**
         * A pinned host must be `https://` and an `https://` host must be pinned: a pinned pairing
         * never connects in plain text, and TLS without the pin is never trusted.
         */
        fun transportOk(host: String, pin: String?): Boolean =
            if (pin.isNullOrEmpty()) host.startsWith("http://")
            else host.startsWith("https://") && PinnedTrustManager.decodePin(pin) != null

        fun start(ctx: Context, host: String, token: String, pin: String?, id: String?) {
            ctx.getSharedPreferences(PREFS, MODE_PRIVATE).edit()
                .putString(KEY_HOST, host).putString(KEY_TOKEN, token)
                .putString(KEY_PIN, pin?.takeIf { it.isNotEmpty() })
                .putString(KEY_ID, id?.takeIf { it.isNotEmpty() }).apply()
            ContextCompat.startForegroundService(ctx, Intent(ctx, NotifyService::class.java))
        }

        /** A pairing is stored (the service should run). */
        fun hasConfig(ctx: Context): Boolean {
            val p = ctx.getSharedPreferences(PREFS, MODE_PRIVATE)
            return p.getString(KEY_HOST, null) != null && p.getString(KEY_TOKEN, null) != null
        }

        fun clearConfig(ctx: Context) {
            ctx.getSharedPreferences(PREFS, MODE_PRIVATE).edit().clear().apply()
        }

        fun stop(ctx: Context) {
            clearConfig(ctx)
            val s = instance
            if (s != null) s.main.post { s.stopEverything() } else ctx.stopService(Intent(ctx, NotifyService::class.java))
        }

        /** The Bluetooth link just came up: connect now instead of waiting out the backoff. */
        fun linkUp() {
            val s = instance ?: return
            s.main.post { if (!s.open) s.reconnectNow() }
        }

        /** Re-show or hide request notifications (visibility or permission changed). */
        fun refresh(ctx: Context) {
            val s = instance ?: return
            s.main.post { s.render() }
        }

        fun setAppVisible(ctx: Context, visible: Boolean) {
            appVisible = visible
            refresh(ctx)
        }

        /** From a notification action: answer through the running service, or start it to send. */
        fun deliver(ctx: Context, req: String, allow: Boolean) {
            val s = instance
            if (s != null) {
                s.main.post { s.decide(req, allow) }
                return
            }
            if (allow) return // a restarted service has no card to check the tool against
            val i = Intent(ctx, NotifyService::class.java)
                .setAction(ACTION_DECIDE).putExtra(EXTRA_REQ, req).putExtra(EXTRA_ALLOW, false)
            try {
                ContextCompat.startForegroundService(ctx, i)
            } catch (e: Exception) {
                Log.w(TAG, "could not start the service to send a decision: ${e.message}")
            }
        }
    }
}
