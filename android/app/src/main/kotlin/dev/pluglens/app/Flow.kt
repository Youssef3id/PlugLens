package dev.pluglens.app

import kotlin.math.max
import kotlin.math.min

/**
 * Keeps the delay short on a slow connection: it holds back new pictures while too many are
 * still on their way, and lowers the bitrate until that stops happening.
 * The same rules as `ios/Sources/PlugLens/Flow.swift`.
 */
class Flow(mbps: Double, fps: Int, val acks: Boolean, wifi: Boolean) {
    /** Timestamps of the frames that have not arrived yet. */
    val waiting = ArrayDeque<Long>()
    /** What the user chose. Never climbs above it, so that a cut always has an effect. */
    private var most = bits(mbps)
    /** Bits per second the connection seems to manage. Starts low on Wi-Fi, not with a jam. */
    var bitrate = if (wifi) min(most, 10_000_000) else most
        private set
    var paused = false
        private set
    /** About a tenth of a second. */
    private val maxWaiting = max(4, fps / 10)

    private var last: Double? = null
    private var windowStart = 0.0
    private var timePaused = 0.0

    fun use(mbps: Double) {
        val old = most
        most = bits(mbps)
        bitrate = if (bitrate == old) most else min(bitrate, most)
    }

    /** `now` is in seconds. The bitrate is judged once per second, by how much of it was spent waiting. */
    fun update(now: Double) {
        val before = last
        if (before == null) windowStart = now else if (paused) timePaused += now - before
        last = now

        if (!paused && waiting.size >= maxWaiting) paused = true
        else if (paused && waiting.size <= 1) paused = false

        val window = now - windowStart
        if (window < 1) return
        val share = timePaused / window
        if (share > 0.15) bitrate = max(LEAST, (bitrate * max(0.5, 1 - share)).toInt())
        else if (share < 0.05) bitrate = min(most.toLong(), bitrate * 107L / 100).toInt()
        windowStart = now
        timePaused = 0.0
    }

    private companion object {
        const val LEAST = 1_500_000
        fun bits(mbps: Double) = max(LEAST, (min(mbps, 200.0) * 1_000_000).toInt())
    }
}
