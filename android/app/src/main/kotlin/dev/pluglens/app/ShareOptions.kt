package dev.pluglens.app

import android.content.Context

/** What the user chose for sharing the screen. The same choices as on the iPhone. */
data class ShareOptions(
    val content: Content = Content.BOTH,
    val quality: Quality = Quality.HIGH,
    /** 60 pictures per second instead of 30. */
    val smooth: Boolean = true,
    /** Turns the volume of the phone to zero while it shares, so only the computer is heard. */
    val silent: Boolean = true,
) {
    enum class Content(val title: String) { BOTH("Screen and sound"), PICTURE("Screen"), SOUND("Sound") }

    enum class Quality(val title: String, val hint: String, val mbps: Double) {
        LIGHT("Light", "For slow Wi-Fi.", 6.0),
        HIGH("High", "Sharp, for cable and good Wi-Fi.", 25.0),
        BEST("Best", "Sharpest, also in fast games. Use the cable.", 60.0),
    }

    val hasPicture get() = content != Content.SOUND
    val hasSound get() = content != Content.PICTURE

    fun save(context: Context) = store(context).edit()
        .putString("content", content.name).putString("quality", quality.name)
        .putBoolean("smooth", smooth).putBoolean("silent", silent).apply()

    companion object {
        private fun store(context: Context) = context.getSharedPreferences("share", Context.MODE_PRIVATE)

        fun load(context: Context): ShareOptions {
            val (store, d) = store(context) to ShareOptions()
            return ShareOptions(
                Content.entries.find { it.name == store.getString("content", null) } ?: d.content,
                Quality.entries.find { it.name == store.getString("quality", null) } ?: d.quality,
                store.getBoolean("smooth", d.smooth),
                store.getBoolean("silent", d.silent),
            )
        }
    }
}
