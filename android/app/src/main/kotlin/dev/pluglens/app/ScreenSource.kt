package dev.pluglens.app

import android.annotation.SuppressLint
import android.content.Context
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.DisplayMetrics
import android.view.Display
import kotlin.concurrent.thread

/** Compresses the screen and records the sound of the apps on it. */
class ScreenSource(private val context: Context, private val projection: MediaProjection) : Source {
    private val worker = HandlerThread("screen", Thread.MAX_PRIORITY).apply { start() }
    /** Owns everything below. */
    private val handler = Handler(worker.looper)
    private val displays = context.getSystemService(DisplayManager::class.java)
    private val volume = PhoneVolume(context)

    @Volatile private var options = ShareOptions.load(context)
    override val mbps get() = options.quality.mbps
    override val fps get() = if (options.smooth) 60 else 30

    private var out: Output? = null
    private var wantsSound = false
    /** Android allows only one per permission, so it stays for the whole time. */
    private var display: VirtualDisplay? = null
    /** Set when the user shares one app instead of the whole screen. */
    private var captured: Pair<Int, Int>? = null
    private var encoder: Encoder? = null
    /** What `encoder` was made for: the size of the screen and the frame rate. */
    private var setup: Triple<Int, Int, Int>? = null
    private var bitrate = 10_000_000
    private var lastPicture = 0L
    @Volatile private var recorder: Recorder? = null

    private val turned = object : DisplayManager.DisplayListener {
        override fun onDisplayChanged(id: Int) {
            if (id == Display.DEFAULT_DISPLAY) refresh()
        }

        override fun onDisplayAdded(id: Int) {}
        override fun onDisplayRemoved(id: Int) {}
    }

    init {
        displays.registerDisplayListener(turned, handler)
    }

    override fun start(out: Output, sound: Boolean) = post {
        this.out = out
        wantsSound = sound
        handler.removeCallbacks(giveVolumeBack)
        // A new connection needs a keyframe and the size, so start over.
        closeEncoder()
        refresh()
        handler.removeCallbacks(tick)
        handler.post(tick)
    }

    override fun stop() = post {
        out = null
        closeEncoder()
        closeRecorder()
        handler.removeCallbacks(tick)
        // Not at once: a Wi-Fi hiccup should not make the phone loud.
        handler.removeCallbacks(giveVolumeBack)
        handler.postDelayed(giveVolumeBack, 4000)
    }

    override fun pause(on: Boolean) = post { encoder?.pause(on) }

    override fun limitBitrate(bitrate: Int) = post {
        this.bitrate = bitrate
        encoder?.setBitrate(bitrate)
    }

    fun optionsChanged() {
        options = ShareOptions.load(context)
        post(::refresh)
    }

    fun resized(width: Int, height: Int) = post {
        captured = width to height
        refresh()
    }

    fun release() {
        post {
            out = null
            closeEncoder()
            closeRecorder()
            display?.release()
            displays.unregisterDisplayListener(turned)
            handler.removeCallbacksAndMessages(null)
            volume.silence(false)
        }
        worker.quitSafely()
    }

    private fun post(action: () -> Unit) {
        handler.post(action)
    }

    private val giveVolumeBack = Runnable { volume.silence(false) }

    /** Says that the phone is still there when nothing else does. */
    private val tick = object : Runnable {
        override fun run() {
            val out = out ?: return
            if (!options.hasPicture) out.noPicture()
            else if (SystemClock.elapsedRealtime() - lastPicture > 500) out.alive()
            handler.postDelayed(this, 200)
        }
    }

    /** Brings everything in line with the options and the size of the screen. */
    private fun refresh() {
        val out = out ?: return
        try {
            if (options.hasPicture) showPicture() else closeEncoder()
        } catch (e: Exception) {
            closeEncoder()
            return out.problem("Could not share the screen: ${e.message}")
        }
        if (options.hasSound && wantsSound) {
            if (recorder == null) recorder = Recorder(out).takeIf(Recorder::start)
        } else {
            closeRecorder()
        }
        volume.silence(recorder != null && options.silent)
    }

    private fun showPicture() {
        val metrics = DisplayMetrics()
        @Suppress("DEPRECATION") // The new way needs a window, and a service has none.
        displays.getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(metrics)
        val (w, h) = captured ?: (metrics.widthPixels to metrics.heightPixels)
        val wanted = Triple(w, h, fps)
        if (wanted == setup) return
        closeEncoder()
        val (width, height) = Encoder.fit(w, h)
        val new = Encoder(width, height, fps, bitrate, true, handler, { data, keyframe, time ->
            lastPicture = SystemClock.elapsedRealtime()
            out?.video(data, keyframe, time, 0)
        }, { out?.problem(it) })
        encoder = new
        setup = wanted
        val old = display
        if (old == null) {
            display = projection.createVirtualDisplay(
                "PlugLens", width, height, metrics.densityDpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, new.surface, null, handler)
        } else {
            old.resize(width, height, metrics.densityDpi)
            old.surface = new.surface
        }
    }

    private fun closeEncoder() {
        display?.surface = null
        encoder?.close()
        encoder = null
        setup = null
    }

    private fun closeRecorder() {
        recorder?.stopped = true
        recorder = null
    }

    private inner class Recorder(private val out: Output) {
        @Volatile var stopped = false

        /** False if the user did not allow it or the phone cannot; then there is only the picture. */
        @SuppressLint("MissingPermission")
        fun start(): Boolean {
            val record = try {
                val sources = AudioPlaybackCaptureConfiguration.Builder(projection)
                    .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                    .addMatchingUsage(AudioAttributes.USAGE_GAME)
                    .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                    .build()
                val format = AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_IN_STEREO).build()
                AudioRecord.Builder().setAudioFormat(format).setBufferSizeInBytes(PART * 8)
                    .setAudioPlaybackCaptureConfig(sources).build().apply { startRecording() }
            } catch (_: Exception) {
                return false
            }
            thread(name = "sound", priority = Thread.MAX_PRIORITY) {
                val part = ByteArray(PART)
                while (!stopped) {
                    val size = record.read(part, 0, PART)
                    if (size <= 0) break
                    out.audio(RATE, 2, part, size)
                }
                runCatching { record.stop() }
                record.release()
            }
            return true
        }
    }

    private companion object {
        const val RATE = 48_000
        /** A hundredth of a second: two channels of two bytes. */
        const val PART = RATE / 100 * 4
    }
}
