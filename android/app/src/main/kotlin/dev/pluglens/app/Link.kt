package dev.pluglens.app

import android.net.LocalServerSocket
import android.net.LocalSocket
import android.os.Build
import android.os.SystemClock
import android.system.Os
import android.system.OsConstants
import android.util.Log
import java.io.DataInputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

/** Where the video comes from: the camera or the screen. The functions may be called on any thread. */
interface Source {
    /** What the user chose. */
    val mbps: Double
    val fps: Int

    fun start(out: Output, sound: Boolean)
    fun stop()
    fun control(settings: CameraSettings) {}
    /** Skips new pictures until the connection has caught up. */
    fun pause(on: Boolean)
    fun limitBitrate(bitrate: Int)
}

/** What a `Source` sends to the PC. */
interface Output {
    fun video(data: ByteArray, keyframe: Boolean, timeUs: Long, turn: Int)
    fun audio(rate: Int, channels: Int, samples: ByteArray, size: Int)
    /** There is only sound, no picture. Repeat it, so the PC knows that the phone is still there. */
    fun noPicture()
    /** The phone is still there, but nothing on its screen moves. */
    fun alive()
    fun info(json: String)
    fun problem(text: String)
}

/**
 * Talks to the PC. Over the cable the PC connects to a socket in this phone through `adb`. Over
 * Wi-Fi the phone calls the PC whose code it scanned.
 */
class Link(
    private val socketName: String,
    private val helloFlags: Int,
    @Volatile private var target: Pairing?,
    private val source: Source,
    /** Called on any thread. */
    private val onState: (State) -> Unit,
) {
    sealed interface State {
        data object Waiting : State
        data object Connected : State
        data class Problem(val text: String) : State
    }

    private val lock = Object()
    private var server: LocalServerSocket? = null
    private var current: Connection? = null
    private var running = false

    fun start() = synchronized(lock) {
        if (running) return
        running = true
        thread(name = "cable") { listen() }
        thread(name = "wifi") { dial() }
        onState(State.Waiting)
    }

    /** For good; make a new `Link` to start again. */
    fun stop() = synchronized(lock) {
        running = false
        server?.let { runCatching { Os.shutdown(it.fileDescriptor, OsConstants.SHUT_RDWR) } }
        current?.close()
        current = null
        source.stop()
        lock.notifyAll()
    }

    fun pair(new: Pairing?) = synchronized(lock) {
        target = new
        lock.notifyAll()
    }

    // MARK: Cable

    private fun listen() {
        while (true) {
            val new = try {
                LocalServerSocket(socketName)
            } catch (_: IOException) {
                // The previous one may still be closing.
                Thread.sleep(200)
                if (synchronized(lock) { !running }) return
                continue
            }
            synchronized(lock) { if (running) server = new }
            try {
                while (synchronized(lock) { running }) accept(new.accept())
            } catch (_: IOException) {
            } finally {
                runCatching { new.close() }
            }
            if (synchronized(lock) { !running }) return
        }
    }

    private fun accept(socket: LocalSocket) {
        // Other apps on the phone can call too. Only `adb` may see the camera or the screen.
        val caller = runCatching { socket.peerCredentials.uid }.getOrDefault(-1)
        if (caller != SHELL && caller != ROOT) return socket.close()
        adopt(Connection(socket.inputStream, socket.outputStream, null) {
            runCatching { socket.shutdownInput() }
            runCatching { socket.shutdownOutput() }
            socket.close()
        })
    }

    // MARK: Wi-Fi

    private fun dial() {
        // The cable gets the chance to be first.
        Thread.sleep(500)
        while (true) {
            val target = synchronized(lock) {
                if (!running) return
                if (current == null) target else null
            }
            if (target != null) {
                val socket = runCatching { target.connect() }.getOrNull()
                if (socket != null) {
                    val new = Connection(socket.getInputStream(), socket.getOutputStream(), target.token, socket::close)
                    if (synchronized(lock) { running && current == null }) adopt(new) else new.close()
                }
            }
            synchronized(lock) { if (running) lock.wait(2000) }
            // Changing the video mode reconnects; give the PC a moment for it.
            Thread.sleep(300)
        }
    }

    private fun adopt(new: Connection) = synchronized(lock) {
        if (!running) return new.close()
        current?.let {
            it.close()
            source.stop()
        }
        current = new
        onState(State.Connected)
        new.open()
    }

    private fun ended(old: Connection) = synchronized(lock) {
        old.close()
        if (old !== current) return
        current = null
        source.stop()
        if (running) onState(State.Waiting)
        lock.notifyAll()
    }

    private class Item(val bytes: ByteArray, val videoTime: Long = -1, val isAudio: Boolean = false)

    /** `token` is set on Wi-Fi only. */
    private inner class Connection(
        input: InputStream,
        private val output: OutputStream,
        private val token: ByteArray?,
        private val closeSocket: () -> Unit,
    ) : Output {
        private val input = DataInputStream(input.buffered())
        private val queue = LinkedBlockingQueue<Item>()
        private val audioWaiting = AtomicInteger()
        @Volatile private var closed = false
        private var flow: Flow? = null

        fun open() {
            token?.let { send(Packet(Packet.AUTH, payload = it)) }
            val name = "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}"
            val codec = if (Encoder.usesHevc) 0 else Packet.H264
            send(Packet(Packet.HELLO, helloFlags or Packet.ACKS or codec, payload = name.toByteArray()))
            thread(name = "send", priority = Thread.MAX_PRIORITY) { until { write(queue.take()) } }
            thread(name = "receive") { until { handle(Packet.read(this.input)) } }
        }

        private inline fun until(step: () -> Unit) {
            try {
                while (!closed) step()
            } catch (e: IOException) {
                if (!closed) Log.i("PlugLens", "connection ended", e)
            }
            ended(this)
        }

        fun close() {
            if (closed) return
            closed = true
            queue.clear()
            // Wakes the sending thread.
            queue.add(Item(ByteArray(0)))
            // Android forbids network use on the main thread, and closing says goodbye to the PC.
            thread { runCatching(closeSocket) }
        }

        private fun send(packet: Packet) {
            if (!closed) queue.add(Item(packet.encoded()))
        }

        private fun write(item: Item) {
            output.write(item.bytes)
            output.flush()
            if (item.isAudio) audioWaiting.addAndGet(-item.bytes.size)
            // An old PC app sends no acks; then this is the best sign there is.
            if (item.videoTime >= 0 && flow?.acks == false) arrived(item.videoTime)
        }

        private fun handle(p: Packet) {
            when (p.kind) {
                Packet.PING -> send(Packet(Packet.PONG, p.flags, p.timeUs, p.payload))
                Packet.ACK -> if (flow?.acks == true) arrived(p.timeUs)
                Packet.CONTROL -> {
                    val settings = runCatching { CameraSettings.parse(String(p.payload)) }.getOrNull() ?: return
                    synchronized(lock) { if (this === current) source.control(settings) }
                    adjust {}
                }
                Packet.START -> synchronized(lock) {
                    if (this !== current) return
                    val new = Flow(source.mbps, source.fps, p.flags and Packet.ACKS != 0, token != null)
                    flow = new
                    source.limitBitrate(new.bitrate)
                    source.start(this, p.flags and Packet.SOUND != 0)
                }
            }
        }

        private fun arrived(time: Long) = adjust { it.waiting.removeAll { sent -> sent <= time } }

        private fun adjust(change: (Flow) -> Unit) {
            val flow = flow ?: return
            synchronized(flow) {
                val (paused, bitrate) = flow.paused to flow.bitrate
                // The user may have chosen another quality.
                flow.use(source.mbps)
                change(flow)
                flow.update(SystemClock.elapsedRealtimeNanos() / 1e9)
                if (closed) return
                if (flow.paused != paused) source.pause(flow.paused)
                if (flow.bitrate != bitrate) source.limitBitrate(flow.bitrate)
            }
        }

        override fun video(data: ByteArray, keyframe: Boolean, timeUs: Long, turn: Int) {
            if (closed) return
            adjust { it.waiting.add(timeUs) }
            val flags = (if (keyframe) Packet.KEYFRAME else 0) or (turn shl Packet.TURN_SHIFT)
            queue.add(Item(Packet(Packet.VIDEO, flags, timeUs, data).encoded(), videoTime = timeUs))
        }

        override fun audio(rate: Int, channels: Int, samples: ByteArray, size: Int) {
            // On a stuck connection, losing sound is better than playing it late.
            if (closed || audioWaiting.get() > 96 * 1024) return
            val payload = java.nio.ByteBuffer.allocate(4 + size).putInt(rate).put(samples, 0, size).array()
            val bytes = Packet(Packet.AUDIO, channels, payload = payload).encoded()
            audioWaiting.addAndGet(bytes.size)
            queue.add(Item(bytes, isAudio = true))
        }

        override fun noPicture() = send(Packet(Packet.AUDIO))
        override fun alive() = send(Packet(Packet.PONG))
        override fun info(json: String) = send(Packet(Packet.INFO, payload = json.toByteArray()))

        override fun problem(text: String) {
            if (closed) return
            onState(State.Problem(text))
            send(Packet(Packet.NOTICE, payload = text.toByteArray()))
        }
    }

    companion object {
        const val CAMERA_SOCKET = "pluglens.camera"
        const val SCREEN_SOCKET = "pluglens.screen"
        private const val ROOT = 0
        private const val SHELL = 2000
    }
}
