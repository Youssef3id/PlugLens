package dev.pluglens.app

import android.content.Context
import android.media.AudioManager

/**
 * Turns the volume of the phone to zero while its sound plays on the computer. Android hands over
 * the sound of apps at full strength whatever the volume is.
 */
class PhoneVolume(context: Context) {
    private val audio = context.getSystemService(AudioManager::class.java)
    /** Kept on disk, because Android may end the app before it can give the volume back. */
    private val store = context.getSharedPreferences("volume", Context.MODE_PRIVATE)

    @Synchronized
    fun silence(on: Boolean) {
        val before = store.getInt(KEY, -1)
        if (on == (before >= 0)) return
        val now = audio.getStreamVolume(STREAM)
        if (on) {
            if (now == 0) return
            store.edit().putInt(KEY, now).apply()
            set(0)
        } else {
            store.edit().remove(KEY).apply()
            // Otherwise the user has chosen another volume since.
            if (now == 0) set(before)
        }
    }

    /** Some phones refuse it in Do Not Disturb. */
    private fun set(volume: Int) {
        runCatching { audio.setStreamVolume(STREAM, volume, 0) }
    }

    private companion object {
        const val STREAM = AudioManager.STREAM_MUSIC
        const val KEY = "before"
    }
}
