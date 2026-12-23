package dev.pluglens.app

import org.json.JSONArray
import org.json.JSONObject

data class Mode(val resolution: String, val fps: Int) {
    val width get() = when (resolution) { "4k" -> 3840; "720p" -> 1280; else -> 1920 }
    val height get() = when (resolution) { "4k" -> 2160; "720p" -> 720; else -> 1080 }

    fun json(): JSONObject = JSONObject().put("resolution", resolution).put("fps", fps)

    companion object {
        val all = listOf("720p", "1080p", "4k").flatMap { size -> listOf(24, 30, 60).map { Mode(size, it) } }
    }
}

/**
 * Everything the PC can set for the camera. It always sends the whole set, so applying it twice
 * is harmless. Keep in step with `Settings` in `crates/cli/src/settings.rs`.
 */
data class CameraSettings(
    val lens: String = "wide",
    val zoom: Double = 1.0,
    val autoFocus: Boolean = true,
    /** 0 is the closest focus, 1 the farthest. */
    val focus: Double = 0.5,
    val autoExposure: Boolean = true,
    val exposureBias: Double = 0.0,
    val iso: Double = 100.0,
    val shutterUs: Double = 16_667.0,
    val autoWhiteBalance: Boolean = true,
    val temperature: Double = 5000.0,
    val tint: Double = 0.0,
    val torch: Double = 0.0,
    val bitrateMbps: Double = 20.0,
    val dimScreen: Boolean = false,
    val mode: Mode = Mode("1080p", 30),
    val stabilization: String = "off",
) {
    companion object {
        fun parse(json: String): CameraSettings {
            val o = JSONObject(json)
            val d = CameraSettings()
            fun number(key: String, other: Double) = o.optDouble(key, other).let { if (it.isFinite()) it else other }
            return CameraSettings(
                lens = o.optString("lens", d.lens),
                zoom = number("zoom", d.zoom),
                autoFocus = o.optBoolean("autoFocus", d.autoFocus),
                focus = number("focus", d.focus),
                autoExposure = o.optBoolean("autoExposure", d.autoExposure),
                exposureBias = number("exposureBias", d.exposureBias),
                iso = number("iso", d.iso),
                shutterUs = number("shutterUs", d.shutterUs),
                autoWhiteBalance = o.optBoolean("autoWhiteBalance", d.autoWhiteBalance),
                temperature = number("temperature", d.temperature),
                tint = number("tint", d.tint),
                torch = number("torch", d.torch),
                bitrateMbps = number("bitrateMbps", d.bitrateMbps).coerceIn(2.0, 120.0),
                dimScreen = o.optBoolean("dimScreen", d.dimScreen),
                mode = Mode(o.optString("resolution", d.mode.resolution), o.optInt("fps", d.mode.fps)),
                stabilization = o.optString("stabilization", d.stabilization),
            )
        }
    }
}

/** What the current lens can do, and what the camera is doing right now. Mirrors `Info` on the PC. */
data class CameraInfo(
    val lenses: List<Pair<String, String>>,
    val modes: List<Mode>,
    val mode: Mode,
    val stabilizations: List<String>,
    val lens: String,
    val maxZoom: Double,
    val canFocus: Boolean,
    val canExpose: Boolean,
    val canSetWhiteBalance: Boolean,
    val hasTorch: Boolean,
    val iso: ClosedRange<Double>,
    val shutterUs: ClosedRange<Double>,
    val bias: ClosedRange<Double>,
    val focusNow: Double,
    val isoNow: Double,
    val shutterNow: Double,
    val temperature: Double,
    val tint: Double,
    /** 0 normal, 1 warm, 2 hot, 3 critical. */
    val heat: Int,
    val bitrateMbps: Double,
) {
    fun json(): String = JSONObject()
        .put("lenses", JSONArray(lenses.map { (id, name) -> JSONObject().put("id", id).put("name", name) }))
        .put("modes", JSONArray(modes.map(Mode::json)))
        .put("mode", mode.json())
        .put("stabilizations", JSONArray(stabilizations))
        .put("canHdr", false)
        .put("lens", lens)
        .put("maxZoom", maxZoom)
        .put("canFocus", canFocus)
        .put("canExpose", canExpose)
        .put("canSetWhiteBalance", canSetWhiteBalance)
        .put("hasTorch", hasTorch)
        .put("minIso", iso.start).put("maxIso", iso.endInclusive)
        .put("minShutterUs", shutterUs.start).put("maxShutterUs", shutterUs.endInclusive)
        .put("minBias", bias.start).put("maxBias", bias.endInclusive)
        .put("focus", focusNow)
        .put("iso", isoNow)
        .put("shutterUs", shutterNow)
        .put("temperature", temperature)
        .put("tint", tint)
        .put("heat", heat)
        .put("bitrateMbps", bitrateMbps)
        .toString()
}
