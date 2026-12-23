package dev.pluglens.app

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecInfo.CodecCapabilities
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Bundle
import android.os.Handler
import android.view.Surface

/** Compresses what is drawn on `surface`, as HEVC, or as H.264 on phones without an HEVC chip. */
class Encoder(
    val width: Int,
    val height: Int,
    fps: Int,
    bitrate: Int,
    /** Skips pictures above `fps`, for a screen that is drawn 120 times per second. */
    limitFps: Boolean,
    /** Everything happens on this thread, also `onFrame`. */
    handler: Handler,
    /** The compressed picture, whether it can be decoded without earlier ones, and its time. */
    private val onFrame: (ByteArray, Boolean, Long) -> Unit,
    private val onError: (String) -> Unit,
) {
    private val codec = MediaCodec.createByCodecName(best.name)
    val surface: Surface
    /** What a decoder needs to know first; sent again with every keyframe. */
    private var config = ByteArray(0)
    private var lastTime = -1L
    private var closed = false

    init {
        val format = MediaFormat.createVideoFormat(mime, width, height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_BIT_RATE, bitrate)
            setInteger(MediaFormat.KEY_FRAME_RATE, fps)
            // Nothing gets lost on the way, so these large frames are rarely needed.
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 10)
            // Reordering would make the PC wait for later frames.
            setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
            setInteger(MediaFormat.KEY_LATENCY, 1)
            setInteger(MediaFormat.KEY_PRIORITY, 0)
            if (limitFps) setFloat(MediaFormat.KEY_MAX_FPS_TO_ENCODER, fps.toFloat())
            // A screen is drawn only when something moves. The repeats make a still one sharp.
            setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 100_000)
            setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709)
            setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED)
            setInteger(MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.COLOR_TRANSFER_SDR_VIDEO)
        }
        try {
            codec.setCallback(object : MediaCodec.Callback() {
                override fun onInputBufferAvailable(codec: MediaCodec, index: Int) {}
                override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) {}
                override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) =
                    output(index, info)

                override fun onError(codec: MediaCodec, e: MediaCodec.CodecException) {
                    if (!closed) onError("Video encoder problem: ${e.diagnosticInfo}")
                }
            }, handler)
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            surface = codec.createInputSurface()
            codec.start()
        } catch (e: Exception) {
            codec.release()
            throw e
        }
    }

    private fun output(index: Int, info: MediaCodec.BufferInfo) {
        if (closed) return
        val data = ByteArray(info.size)
        codec.getOutputBuffer(index)?.apply { position(info.offset) }?.get(data)
        codec.releaseOutputBuffer(index, false)
        if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
            config = data
            return
        }
        if (data.isEmpty()) return
        val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
        // The PC answers with this time, so no two frames may share one.
        lastTime = maxOf(info.presentationTimeUs, lastTime + 1)
        onFrame(if (key) config + data else data, key, lastTime)
    }

    fun setBitrate(bitrate: Int) = set(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, bitrate)

    /** Drops pictures before they are compressed, so the ones that follow still fit together. */
    fun pause(on: Boolean) = set(MediaCodec.PARAMETER_KEY_SUSPEND, if (on) 1 else 0)

    fun requestKeyframe() = set(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0)

    private fun set(key: String, value: Int) {
        if (!closed) runCatching { codec.setParameters(Bundle().apply { putInt(key, value) }) }
    }

    fun close() {
        if (closed) return
        closed = true
        runCatching { codec.stop() }
        codec.release()
        surface.release()
    }

    companion object {
        private fun find(mime: String, needsChip: Boolean) =
            MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
                .filter { it.isEncoder && mime in it.supportedTypes && (it.isHardwareAccelerated || !needsChip) }
                .maxByOrNull { it.isHardwareAccelerated }

        private val hevc = find(MediaFormat.MIMETYPE_VIDEO_HEVC, needsChip = true)
        val usesHevc = hevc != null
        private val mime = if (usesHevc) MediaFormat.MIMETYPE_VIDEO_HEVC else MediaFormat.MIMETYPE_VIDEO_AVC
        private val best: MediaCodecInfo by lazy {
            hevc ?: find(mime, needsChip = false) ?: throw IllegalStateException("this phone has no video encoder")
        }

        private val limits by lazy { best.getCapabilitiesForType(mime).videoCapabilities!! }

        fun supports(mode: Mode) =
            limits.areSizeAndRateSupported(mode.width, mode.height, mode.fps.toDouble())

        /** The largest size with this shape that the encoder takes; the full size on most phones. */
        fun fit(width: Int, height: Int): Pair<Int, Int> {
            for (percent in 100 downTo 25) {
                val w = width * percent / 100 / limits.widthAlignment * limits.widthAlignment
                val h = height * percent / 100 / limits.heightAlignment * limits.heightAlignment
                if (limits.isSizeSupported(w, h)) return w to h
            }
            throw IllegalStateException("this phone cannot record its screen")
        }
    }
}
