package dev.pluglens.app

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.Switch
import android.widget.TextView

/** The parts that the pages are made of, in the brand's look. */
class Ui(private val context: Context) {
    val text = context.getColor(R.color.text)
    val back = context.getColor(R.color.back)
    val ink = context.getColor(R.color.ink)
    val coral = context.getColor(R.color.coral)
    val soft = fade(text, 0.07f)
    private val dim = fade(text, 0.65f)

    fun dp(value: Number) = (value.toFloat() * context.resources.displayMetrics.density).toInt()

    fun fade(color: Int, strength: Float) =
        Color.argb((255 * strength).toInt(), Color.red(color), Color.green(color), Color.blue(color))

    fun column(vararg views: View) = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        views.forEach(::addView)
    }

    fun row(vararg views: View) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL
        views.forEach(::addView)
    }

    fun label(words: String, size: Float = 15f, bold: Boolean = false, color: Int = text) = TextView(context).apply {
        text = words
        textSize = size
        setTextColor(color)
        if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }

    fun note(words: String, size: Float = 14f) = label(words, size, color = dim)

    fun box(color: Int, radius: Number, line: Int? = null) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = dp(radius).toFloat()
        line?.let { setStroke(dp(1), it) }
    }

    fun <V : View> V.pressable(shape: GradientDrawable, action: () -> Unit): V = apply {
        val mask = GradientDrawable().apply {
            setColor(Color.WHITE)
            cornerRadius = shape.cornerRadius
        }
        background = RippleDrawable(ColorStateList.valueOf(fade(text, 0.15f)), shape, mask)
        isClickable = true
        isFocusable = true
        setOnClickListener { action() }
    }

    fun link(words: String, action: () -> Unit) = label(words, bold = true).apply {
        gravity = Gravity.CENTER_VERTICAL
        minHeight = dp(48)
        setPadding(0, 0, dp(24), 0)
        pressable(box(Color.TRANSPARENT, 8), action)
    }

    /** The one main action of a page. */
    fun mainButton(words: String, action: () -> Unit) = label(words, 17f, true, ink).apply {
        gravity = Gravity.CENTER
        minHeight = dp(56)
        pressable(box(coral, 16), action)
    }

    fun card(title: String, note: String, live: Boolean, enabled: Boolean, action: () -> Unit): View {
        val color = if (live) ink else text
        return column(label(title, 20f, true, color), label(note, 15f, color = fade(color, 0.75f)).apply {
            setPadding(0, dp(3), 0, 0)
        }).apply {
            setPadding(dp(18), dp(18), dp(18), dp(18))
            pressable(box(if (live) coral else soft, 18), action)
            isEnabled = enabled
            alpha = if (enabled) 1f else 0.4f
        }
    }

    /** One of a few; `chosen` is filled. */
    fun <T> choice(all: List<T>, chosen: T, name: (T) -> String, choose: (T) -> Unit) = row().apply {
        background = box(soft, 12)
        setPadding(dp(3), dp(3), dp(3), dp(3))
        for (item in all) {
            val on = item == chosen
            addView(label(name(item), 14f, on, if (on) back else text).apply {
                gravity = Gravity.CENTER
                minHeight = dp(44)
                isSelected = on
                setPadding(dp(6), 0, dp(6), 0)
                pressable(box(if (on) this@Ui.text else Color.TRANSPARENT, 10)) { choose(item) }
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        }
    }

    fun switch(title: String, note: String, on: Boolean, change: (Boolean) -> Unit): View {
        val button = Switch(context).apply {
            isChecked = on
            contentDescription = title
            setOnCheckedChangeListener { _, new -> change(new) }
        }
        val words = column(label(title, 16f), note(note, 13f))
        return row().apply {
            minimumHeight = dp(56)
            addView(words, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(12) })
            addView(button)
            setOnClickListener { button.toggle() }
        }
    }

    fun LinearLayout.add(view: View, top: Number = 0) = addView(
        view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(top) })
}
