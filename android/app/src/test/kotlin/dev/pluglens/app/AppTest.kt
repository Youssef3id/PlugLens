package dev.pluglens.app

import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import java.io.DataInputStream
import java.io.IOException
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class AppTest {
    /** The same bytes as in the test of `crates/protocol`. */
    @Test
    fun packetsMatchThePc() {
        val bytes = "IPCM".toByteArray() +
            byteArrayOf(1, 2, 0x0A, 0x0B, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 3) + "abc".toByteArray()
        assertArrayEquals(bytes, Packet(Packet.PING, 0x0A0B, 0x0102030405060708, "abc".toByteArray()).encoded())
        val back = Packet.read(DataInputStream(bytes.inputStream()))
        assertEquals(0x0A0B, back.flags)
        assertEquals(0x0102030405060708, back.timeUs)
        assertEquals("abc", String(back.payload))
        for ((place, value) in listOf(0 to 9, 4 to 9, 16 to -1)) {
            val bad = bytes.clone().also { it[place] = value.toByte() }
            assertThrows(IOException::class.java) { Packet.read(DataInputStream(bad.inputStream())) }
        }
    }

    private val code = "pluglens://pair?h=192.168.1.5&p=7798&t=${"A".repeat(43)}&f=${"_".repeat(42)}8&n=my-pc"

    @Test
    fun readsTheCodeOfThePc() {
        val pairing = Pairing.parse(code)!!
        assertEquals("192.168.1.5", pairing.host)
        assertEquals(7798, pairing.port)
        assertEquals("my-pc", pairing.name)
        assertEquals(32, pairing.token.size)
        for (bad in listOf("", "https://example.com", code.replace("7798", "0"), code.replace("&t=A", "&t="),
            code.replace("h=192.168.1.5", "h="), code.replace("pair", "other"))) assertNull(bad, Pairing.parse(bad))
    }

    @Test
    fun findsTheCodeInAPicture() {
        val matrix = QRCodeWriter().encode(code, BarcodeFormat.QR_CODE, 500, 500)
        val (width, height, row) = Triple(1280, 720, 1300)
        val light = ByteArray(row * height) { -1 }
        for (y in 0 until 500) for (x in 0 until 500) if (matrix[x, y]) light[(y + 100) * row + x + 300] = 0
        assertEquals(code, Scanner.read(light, row, width, height))
        assertNull(Scanner.read(ByteArray(row * height), row, width, height))
    }

    @Test
    fun aSlowConnectionGetsLessAndAGoodOneClimbsBack() {
        val flow = Flow(20.0, 30, acks = true, wifi = false)
        assertEquals(20_000_000, flow.bitrate)
        flow.update(0.0)
        repeat(4) { flow.waiting.add(it.toLong()) }
        flow.update(0.1)
        assertTrue(flow.paused)
        flow.update(1.1)
        assertEquals(10_000_000, flow.bitrate)
        flow.waiting.clear()
        flow.update(1.2)
        assertFalse(flow.paused)
        for (i in 3..40) flow.update(i.toDouble())
        assertEquals(20_000_000, flow.bitrate)
        flow.use(5.0)
        assertEquals(5_000_000, flow.bitrate)
        assertEquals(10_000_000, Flow(20.0, 30, acks = true, wifi = true).bitrate)
    }

    @Test
    fun understandsThePcAndSurvivesNonsense() {
        val s = CameraSettings.parse("""{"lens":"front","zoom":2.5,"resolution":"4k","fps":60,"unknown":1}""")
        assertEquals("front", s.lens)
        assertEquals(2.5, s.zoom, 0.0)
        assertEquals(Mode("4k", 60), s.mode)
        assertEquals(CameraSettings().iso, s.iso, 0.0)
        assertEquals(120.0, CameraSettings.parse("""{"bitrateMbps":1e9}""").bitrateMbps, 0.0)
    }

    /** The PC refuses a report with a field missing. */
    @Test
    fun reportsEveryFieldThePcNeeds() {
        val range = 0.0..1.0
        val info = JSONObject(CameraInfo(listOf("wide" to "Main"), Mode.all, Mode.all[0], listOf("off"), "wide", 8.0,
            true, true, true, true, range, range, range, 0.5, 100.0, 1.0, 5000.0, 0.0, 0, 20.0).json())
        for (key in listOf("lenses", "modes", "mode", "stabilizations", "canHdr", "lens", "maxZoom", "canFocus",
            "canExpose", "canSetWhiteBalance", "hasTorch", "minIso", "maxIso", "minShutterUs", "maxShutterUs", "minBias",
            "maxBias", "focus", "iso", "shutterUs", "temperature", "tint", "heat", "bitrateMbps")) assertTrue(key, info.has(key))
        assertEquals(9, info.getJSONArray("modes").length())
    }

    @Test
    fun whiteBalanceGoesBothWays() {
        // Turns XYZ into the usual screen colours, like a very ordinary sensor.
        val balance = WhiteBalance(doubleArrayOf(3.24, -1.54, -0.50, -0.97, 1.88, 0.04, 0.06, -0.20, 1.06))
        for (kelvin in listOf(3000.0, 5000.0, 6500.0, 8500.0)) for (tint in listOf(-60.0, 0.0, 60.0)) {
            val (backKelvin, backTint) = balance.describe(balance.gains(kelvin, tint))
            assertEquals(kelvin, backKelvin, 51.0)
            assertEquals(tint, backTint, 3.0)
        }
        // Warm light has much red, so it needs more blue to look white.
        val (warm, cold) = balance.gains(3000.0, 0.0) to balance.gains(8000.0, 0.0)
        assertTrue(warm.blue > warm.red && cold.red > cold.blue)
        val g = balance.gains(5000.0, 40.0)
        assertEquals(1.0, minOf(g.red, g.green, g.blue), 1e-9)
    }
}
