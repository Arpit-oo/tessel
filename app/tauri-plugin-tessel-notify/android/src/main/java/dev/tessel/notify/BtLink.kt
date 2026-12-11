package dev.tessel.notify

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothSocket
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicInteger

/**
 * Bluetooth link, tablet side (protocol v1, see `crates/tessel-link`): a wireless `adb reverse`.
 *
 * Connects a secure RFCOMM socket to the paired PC, then listens on this device's
 * `127.0.0.1:7420` and `127.0.0.1:7443` and carries every connection made there to the PC as a
 * numbered stream; the PC opens each one to its own plain or TLS port. The deck's relay and the
 * notify service connect to `127.0.0.1` exactly as over USB, so TLS with the pinned key and the
 * token checks run end to end and Bluetooth is only a pipe.
 *
 * The listeners exist only while the link is up, so a plugged-in cable's `adb reverse` can take
 * the ports whenever Bluetooth is down. Lives in the app process, which the notify service keeps
 * alive, so lock-screen approvals keep working with the app closed.
 */
object BtLink {
    private const val TAG = "TesselBt"
    val SERVICE_UUID: UUID = UUID.fromString("5e7d6c3a-1b2f-4c8e-9a41-7e55e1a7d001")
    private const val PREFS = "tessel.bt"
    private const val KEY_ADDRESS = "address"
    private const val KEY_NAME = "name"

    /** Local port → OPEN target (0 = the PC's plain port, 1 = its TLS port). */
    private val PORTS = linkedMapOf(7420 to 0, 7443 to 1)

    private const val T_HELLO = 0
    private const val T_OPEN = 1
    private const val T_DATA = 2
    private const val T_FIN = 3
    private const val T_RST = 4
    private const val T_WINDOW = 5
    private const val T_PING = 6
    private const val T_PONG = 7
    private val MAGIC = byteArrayOf('T'.code.toByte(), 'S'.code.toByte(), 'L'.code.toByte(), 'K'.code.toByte())
    private const val VERSION: Byte = 1
    private const val MAX_PAYLOAD = 16 * 1024
    private const val WINDOW = 256 * 1024
    private const val PING_MS = 15_000L
    private const val IDLE_MS = 45_000L
    private const val BIND_RETRY_MS = 3_000L
    private const val MIN_BACKOFF_MS = 2_000L
    private const val MAX_BACKOFF_MS = 30_000L

    /** `off`, `connecting`, `up`, `no_permission`, `no_adapter`, `bluetooth_off`. */
    @Volatile
    var state: String = "off"
        private set

    @Volatile
    var lastError: String? = null
        private set

    /** Some local port could not be bound (a cable's `adb reverse` holds it). */
    @Volatile
    var portBusy: Boolean = false
        private set

    private val lock = Object()
    private var generation = 0
    private var supervisor: Thread? = null
    @Volatile
    private var current: Link? = null

    fun hasPermission(ctx: Context): Boolean =
        Build.VERSION.SDK_INT < 31 ||
            ctx.checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED

    private fun adapter(ctx: Context): BluetoothAdapter? =
        (ctx.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager)?.adapter

    /** Paired (bonded) devices: `[name, address]`. Needs [hasPermission]. */
    @SuppressLint("MissingPermission")
    data class Bonded(val name: String, val address: String, val computer: Boolean)

    fun bonded(ctx: Context): List<Bonded> {
        val a = adapter(ctx) ?: return emptyList()
        return a.bondedDevices.orEmpty()
            .map {
                val computer = it.bluetoothClass?.majorDeviceClass == android.bluetooth.BluetoothClass.Device.Major.COMPUTER
                Bonded(it.name ?: it.address, it.address, computer)
            }
            .sortedBy { it.name.lowercase() }
    }

    fun savedAddress(ctx: Context): String? =
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY_ADDRESS, null)

    fun savedName(ctx: Context): String? =
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY_NAME, null)

    /** Use the PC at [address] from now on (saved; reconnects after reboots). */
    fun start(ctx: Context, address: String, name: String?) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString(KEY_ADDRESS, address).putString(KEY_NAME, name).apply()
        restart(ctx.applicationContext, address)
    }

    /** Run the saved link if there is one and it isn't running (app start, service start). */
    fun resume(ctx: Context) {
        val address = savedAddress(ctx) ?: return
        synchronized(lock) { if (supervisor?.isAlive == true) return }
        restart(ctx.applicationContext, address)
    }

    /** Stop and forget the link. */
    fun stop(ctx: Context) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().clear().apply()
        synchronized(lock) {
            generation++
            supervisor?.interrupt()
            supervisor = null
            current?.close()
            current = null
        }
        state = "off"
        lastError = null
        portBusy = false
    }

    private fun restart(ctx: Context, address: String) {
        val gen: Int
        synchronized(lock) {
            generation++
            gen = generation
            supervisor?.interrupt()
            current?.close()
            current = null
        }
        val t = Thread({ supervise(ctx, address, gen) }, "tessel-bt")
        t.isDaemon = true
        synchronized(lock) { supervisor = t }
        t.start()
    }

    private fun alive(gen: Int) = synchronized(lock) { gen == generation }

    @SuppressLint("MissingPermission")
    private fun supervise(ctx: Context, address: String, gen: Int) {
        var backoff = MIN_BACKOFF_MS
        while (alive(gen)) {
            val a = adapter(ctx)
            state = when {
                a == null -> "no_adapter"
                !hasPermission(ctx) -> "no_permission"
                !a.isEnabled -> "bluetooth_off"
                else -> "connecting"
            }
            if (state == "connecting") {
                var sock: BluetoothSocket? = null
                try {
                    sock = a!!.getRemoteDevice(address).createRfcommSocketToServiceRecord(SERVICE_UUID)
                    // Needs BLUETOOTH_SCAN on Android 12+, which we don't ask for; it only speeds up connect.
                    try { a.cancelDiscovery() } catch (_: SecurityException) {}
                    sock.connect()
                    val link = Link(sock)
                    val stale = synchronized(lock) {
                        if (gen == generation) { current = link; false } else true
                    }
                    if (stale) {
                        link.close()
                        break
                    }
                    link.run { up ->
                        if (up) {
                            state = "up"
                            lastError = null
                            backoff = MIN_BACKOFF_MS
                            NotifyService.linkUp()
                        }
                    }
                    Log.i(TAG, "link closed")
                } catch (e: Exception) {
                    lastError = e.message ?: e.javaClass.simpleName
                    Log.i(TAG, "link: $lastError")
                    try { sock?.close() } catch (_: IOException) {}
                } finally {
                    synchronized(lock) { if (gen == generation) current = null }
                    portBusy = false
                }
                if (alive(gen)) state = "connecting"
            }
            try {
                Thread.sleep(backoff)
            } catch (_: InterruptedException) {
                if (!alive(gen)) break
            }
            backoff = (backoff * 2).coerceAtMost(MAX_BACKOFF_MS)
        }
    }

    /** One RFCOMM connection carrying many streams. */
    private class Link(private val sock: BluetoothSocket) {
        private val input = DataInputStream(BufferedInputStream(sock.inputStream, 32 * 1024))
        private val output = DataOutputStream(BufferedOutputStream(sock.outputStream, 32 * 1024))
        private val streams = ConcurrentHashMap<Int, Stream>()
        private val nextId = AtomicInteger(1)
        private val servers = ArrayList<ServerSocket>()
        @Volatile
        private var closed = false
        @Volatile
        private var lastRx = System.currentTimeMillis()

        fun send(type: Int, stream: Int, payload: ByteArray = EMPTY, off: Int = 0, len: Int = payload.size) {
            synchronized(output) {
                output.writeByte(type)
                output.writeInt(stream)
                output.writeShort(len)
                output.write(payload, off, len)
                output.flush()
            }
        }

        fun close() {
            if (closed) return
            closed = true
            try { sock.close() } catch (_: IOException) {}
            synchronized(servers) {
                for (s in servers) try { s.close() } catch (_: IOException) {}
                servers.clear()
            }
            for (s in streams.values) s.abort()
            streams.clear()
        }

        /** Handshake, then serve until the link ends. [onUp] runs once after HELLO. */
        fun run(onUp: (Boolean) -> Unit) {
            try {
                send(T_HELLO, 0, MAGIC + VERSION)
                val hello = readFrame() ?: throw IOException("PC hung up")
                if (hello.type != T_HELLO || hello.payload.size != 5 ||
                    !hello.payload.copyOfRange(0, 4).contentEquals(MAGIC) || hello.payload[4] != VERSION
                ) throw IOException("the PC speaks another link version: update Tessel on both")
                onUp(true)
                startPinger()
                for ((port, target) in PORTS) startListener(port, target)
                while (!closed) {
                    val f = readFrame() ?: break
                    lastRx = System.currentTimeMillis()
                    dispatch(f)
                }
            } finally {
                close()
            }
        }

        private class Frame(val type: Int, val stream: Int, val payload: ByteArray)

        private fun readFrame(): Frame? {
            val type = try { input.readUnsignedByte() } catch (_: java.io.EOFException) { return null }
            val stream = input.readInt()
            val len = input.readUnsignedShort()
            if (len > MAX_PAYLOAD) throw IOException("oversized frame")
            val p = ByteArray(len)
            input.readFully(p)
            return Frame(type, stream, p)
        }

        private fun dispatch(f: Frame) {
            when (f.type) {
                T_PONG, T_HELLO -> {}
                T_PING -> send(T_PONG, 0, f.payload)
                T_DATA -> streams[f.stream]?.inbound(f.payload)
                T_FIN -> streams[f.stream]?.inboundFin()
                T_RST -> streams.remove(f.stream)?.abort()
                T_WINDOW -> {
                    if (f.payload.size == 4) {
                        val n = ((f.payload[0].toInt() and 0xff) shl 24) or ((f.payload[1].toInt() and 0xff) shl 16) or
                            ((f.payload[2].toInt() and 0xff) shl 8) or (f.payload[3].toInt() and 0xff)
                        streams[f.stream]?.credit(n)
                    }
                }
                else -> throw IOException("unknown frame type ${f.type}")
            }
        }

        private fun startPinger() {
            val t = Thread({
                val token = ByteArray(8)
                while (!closed) {
                    try {
                        Thread.sleep(PING_MS)
                    } catch (_: InterruptedException) {
                        return@Thread
                    }
                    if (closed) return@Thread
                    if (System.currentTimeMillis() - lastRx > IDLE_MS) {
                        Log.i(TAG, "PC went quiet; dropping the link")
                        close()
                        return@Thread
                    }
                    try { send(T_PING, 0, token) } catch (_: IOException) { close(); return@Thread }
                }
            }, "tessel-bt-ping")
            t.isDaemon = true
            t.start()
        }

        private fun startListener(port: Int, target: Int) {
            val t = Thread({
                var server: ServerSocket? = null
                while (!closed && server == null) {
                    try {
                        // SO_REUSEADDR before bind: connections from the last link may sit in TIME_WAIT.
                        server = ServerSocket().also {
                            it.reuseAddress = true
                            it.bind(InetSocketAddress(InetAddress.getByName("127.0.0.1"), port), 16)
                        }
                    } catch (e: IOException) {
                        portBusy = true // most likely a USB cable's adb reverse; it serves the deck meanwhile
                        try { Thread.sleep(BIND_RETRY_MS) } catch (_: InterruptedException) { return@Thread }
                    }
                }
                val s = server ?: return@Thread
                synchronized(servers) {
                    if (closed) { try { s.close() } catch (_: IOException) {}; return@Thread }
                    servers.add(s)
                }
                if (servers.size == PORTS.size) portBusy = false
                while (!closed) {
                    val client = try { s.accept() } catch (_: IOException) { break }
                    if (!client.inetAddress.isLoopbackAddress) { client.close(); continue }
                    client.tcpNoDelay = true
                    val id = nextId.getAndIncrement()
                    val st = Stream(this, id, client)
                    streams[id] = st
                    try {
                        send(T_OPEN, id, byteArrayOf(target.toByte()))
                    } catch (_: IOException) {
                        st.abort()
                        close()
                        break
                    }
                    st.start()
                }
            }, "tessel-bt-listen-$port")
            t.isDaemon = true
            t.start()
        }

        fun finished(id: Int) {
            streams.remove(id)
        }
    }

    /** One local connection ↔ one link stream, with flow control both ways. */
    private class Stream(private val link: Link, private val id: Int, private val local: Socket) {
        private val queue = LinkedBlockingQueue<ByteArray>()
        private val creditLock = Object()
        private var credit = WINDOW
        @Volatile
        private var dead = false
        private var sentFin = false
        private var gotFin = false

        fun start() {
            Thread({ uplink() }, "tessel-bt-up-$id").apply { isDaemon = true; start() }
            Thread({ downlink() }, "tessel-bt-down-$id").apply { isDaemon = true; start() }
        }

        fun inbound(bytes: ByteArray) {
            if (!dead) queue.offer(bytes)
        }

        fun inboundFin() {
            if (!dead) queue.offer(FIN_MARK)
        }

        fun credit(n: Int) {
            synchronized(creditLock) {
                credit = (credit.toLong() + n).coerceAtMost(64L * WINDOW).toInt()
                creditLock.notifyAll()
            }
        }

        /** Closed by the PC (RST) or the link going down. */
        fun abort() {
            if (dead) return
            dead = true
            try { local.close() } catch (_: IOException) {}
            queue.offer(FIN_MARK)
            synchronized(creditLock) { creditLock.notifyAll() }
        }

        /** Local socket failed: tell the PC, then close. */
        private fun reset() {
            if (dead) return
            try { link.send(T_RST, id) } catch (_: IOException) {}
            abort()
            link.finished(id)
        }

        private fun halfDone(fin: Boolean) {
            synchronized(this) {
                if (fin) sentFin = true else gotFin = true
                if (sentFin && gotFin) {
                    dead = true
                    try { local.close() } catch (_: IOException) {}
                    link.finished(id)
                }
            }
        }

        /** Local socket → PC, never more than the PC has credited. */
        private fun downlink() {
            val buf = ByteArray(MAX_PAYLOAD)
            try {
                val inp = local.getInputStream()
                while (!dead) {
                    val allowed: Int
                    synchronized(creditLock) {
                        while (credit <= 0 && !dead) creditLock.wait()
                        allowed = credit.coerceAtMost(MAX_PAYLOAD)
                    }
                    if (dead) return
                    val n = inp.read(buf, 0, allowed)
                    if (n < 0) {
                        link.send(T_FIN, id)
                        halfDone(true)
                        return
                    }
                    synchronized(creditLock) { credit -= n }
                    link.send(T_DATA, id, buf, 0, n)
                }
            } catch (_: Exception) {
                reset()
            }
        }

        /** PC → local socket; credits each chunk back once written. */
        private fun uplink() {
            try {
                val out = local.getOutputStream()
                while (true) {
                    val b = queue.take()
                    if (dead) return
                    if (b === FIN_MARK) {
                        try { local.shutdownOutput() } catch (_: IOException) {}
                        halfDone(false)
                        return
                    }
                    out.write(b)
                    out.flush()
                    link.send(T_WINDOW, id, byteArrayOf((b.size ushr 24).toByte(), (b.size ushr 16).toByte(), (b.size ushr 8).toByte(), b.size.toByte()))
                }
            } catch (_: Exception) {
                reset()
            }
        }
    }

    private val EMPTY = ByteArray(0)
    private val FIN_MARK = ByteArray(0)
}
