package dev.pluglens.app

import java.io.DataInputStream
import java.io.IOException
import java.nio.ByteBuffer

/** Wire format shared with the PC. Keep in step with `crates/protocol/src/lib.rs`. */
class Packet(val kind: Int, val flags: Int = 0, val timeUs: Long = 0, val payload: ByteArray = ByteArray(0)) {
    fun encoded(): ByteArray = ByteBuffer.allocate(HEADER + payload.size)
        .putInt(MAGIC).put(VERSION).put(kind.toByte()).putShort(flags.toShort())
        .putLong(timeUs).putInt(payload.size).put(payload).array()

    companion object {
        const val HELLO = 1
        const val PING = 2
        const val PONG = 3
        const val START = 4
        const val VIDEO = 5
        const val NOTICE = 6
        const val INFO = 7
        const val CONTROL = 8
        const val AUTH = 9
        const val ACK = 10
        const val AUDIO = 11

        const val KEYFRAME = 1
        /** On `HELLO`: the phone wants an `ACK` per frame. On `START`: the PC sends them. */
        const val ACKS = 1
        /** On `HELLO`: the video is H.264, because this phone cannot compress HEVC. */
        const val H264 = 2
        /** On `HELLO`: the video is the screen, not the camera. */
        const val SCREEN = 4
        /** On `START`: the PC can play `AUDIO`. */
        const val SOUND = 2
        /** Where the flags of a `VIDEO` packet hold the quarter turns clockwise that make it upright. */
        const val TURN_SHIFT = 4

        private const val HEADER = 20
        private const val VERSION: Byte = 1
        private const val MAGIC = 0x4950434D // IPCM
        /** `pluglens probe` sends 1 MiB; everything else is small. */
        private const val MAX_PAYLOAD = 2 * 1024 * 1024

        fun read(from: DataInputStream): Packet {
            val header = ByteArray(HEADER).also(from::readFully).let(ByteBuffer::wrap)
            if (header.getInt() != MAGIC || header.get() != VERSION) throw IOException("not a PlugLens stream")
            val kind = header.get().toInt()
            val flags = header.getShort().toInt() and 0xFFFF
            val time = header.getLong()
            val size = header.getInt()
            if (size !in 0..MAX_PAYLOAD) throw IOException("bad length")
            return Packet(kind, flags, time, ByteArray(size).also(from::readFully))
        }
    }
}
