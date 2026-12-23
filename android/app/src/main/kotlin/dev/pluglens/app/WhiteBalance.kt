package dev.pluglens.app

import kotlin.math.abs
import kotlin.math.sqrt

/**
 * Translates between a colour temperature and the gains of a camera sensor. `matrix` has 9 values
 * by row and turns XYZ colours into what this sensor sees.
 */
class WhiteBalance(private val matrix: DoubleArray) {
    data class Gains(val red: Double, val green: Double, val blue: Double)

    /** Red and blue compared to green, for light of this temperature. */
    private fun ratios(kelvin: Double): Pair<Double, Double> {
        val (x, y) = whitePoint(kelvin)
        val light = doubleArrayOf(x / y, 1.0, (1 - x - y) / y)
        val seen = DoubleArray(3) { row -> (0..2).sumOf { matrix[row * 3 + it] * light[it] }.coerceAtLeast(0.01) }
        return seen[1] / seen[0] to seen[1] / seen[2]
    }

    fun gains(kelvin: Double, tint: Double): Gains {
        val (red, blue) = ratios(kelvin.coerceIn(2500.0, 9000.0))
        val green = 1 - tint.coerceIn(-100.0, 100.0) / STRENGTH
        // A gain below 1 would colour the brightest parts.
        val least = minOf(red, blue, green)
        return Gains(red / least, green / least, blue / least)
    }

    /** The temperature and the tint that give these gains. */
    fun describe(g: Gains): Pair<Double, Double> {
        val wanted = g.red / g.blue
        val kelvin = (2500..9000 step 50).minBy {
            val (red, blue) = ratios(it.toDouble())
            abs(red / blue / wanted - 1)
        }.toDouble()
        val (red, blue) = ratios(kelvin)
        val green = g.green * sqrt(red * blue / (g.red * g.blue))
        return kelvin to ((1 - green) * STRENGTH).coerceIn(-100.0, 100.0)
    }

    private companion object {
        /** The strongest tint changes green by a quarter. */
        const val STRENGTH = 400.0

        /** The colour of a glowing body, by the formula of Kim and others (2002). */
        fun whitePoint(kelvin: Double): Pair<Double, Double> {
            val t = 1000 / kelvin
            val x = if (kelvin <= 4000) ((-0.2661239 * t - 0.2343589) * t + 0.8776956) * t + 0.179910
            else ((-3.0258469 * t + 2.1070379) * t + 0.2226347) * t + 0.240390
            val y = if (kelvin <= 4000) ((-0.9549476 * x - 1.37418593) * x + 2.09137015) * x - 0.16748867
            else ((3.0817580 * x - 5.87338670) * x + 3.75112997) * x - 0.37001483
            return x to y
        }
    }
}
