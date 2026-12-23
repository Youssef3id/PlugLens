package dev.pluglens.app

import android.Manifest.permission.CAMERA
import android.Manifest.permission.POST_NOTIFICATIONS
import android.Manifest.permission.RECORD_AUDIO
import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.content.res.Configuration
import android.graphics.Color
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.Gravity
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView

/** All pages. Nothing uses the camera before the user chooses. */
class MainActivity : Activity() {
    private enum class Page { HOME, WEBCAM, SHARE, SCAN }

    private lateinit var ui: Ui
    private lateinit var root: FrameLayout
    private var page = Page.HOME
    /** Where the scanner returns to. */
    private var before = Page.HOME
    private var pairing: Pairing? = null
    /** Runs only while the webcam page is on the screen, because Android stops hidden cameras. */
    private var camera: CameraSource? = null
    private var link: Link? = null
    private var visible = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        ui = Ui(this)
        pairing = Pairing.load(this)
        root = FrameLayout(this)
        // The pages end where the system's own bars begin; the camera picture does not.
        root.setOnApplyWindowInsetsListener { _, insets ->
            insetsNow = insets
            pad()
            insets
        }
        setContentView(root)
        if (Build.VERSION.SDK_INT >= 30) window.setDecorFitsSystemWindows(false)
        if (Build.VERSION.SDK_INT >= 33) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(0) { goBack() }
        }
        show(if (ShareService.isOn) Page.SHARE else Page.HOME)
    }

    override fun onStart() {
        super.onStart()
        visible = true
        // If Android ended the app while it was sharing, the volume is still zero.
        if (!ShareService.isOn) PhoneVolume(this).silence(false)
        ShareService.listener = { if (page == Page.HOME || page == Page.SHARE) show(page) }
        show(if (ShareService.isOn) Page.SHARE else page)
    }

    override fun onStop() {
        visible = false
        ShareService.listener = null
        stopCamera()
        super.onStop()
    }

    @SuppressLint("GestureBackNavigation")
    @Deprecated("Android 13 and later use the dispatcher in onCreate")
    override fun onBackPressed() = goBack()

    private fun goBack() = when (page) {
        Page.HOME -> finish()
        Page.SCAN -> show(before)
        else -> show(Page.HOME)
    }

    override fun onConfigurationChanged(new: Configuration) {
        super.onConfigurationChanged(new)
        fitPicture()
    }

    // MARK: Pages

    private var insetsNow: WindowInsets? = null
    /** The part of the page that keeps away from the system's bars. */
    private var content: View? = null

    @Suppress("DEPRECATION") // The new names need Android 11.
    private fun pad() {
        val i = insetsNow ?: return
        val cut = i.displayCutout
        content?.setPadding(
            maxOf(i.systemWindowInsetLeft, cut?.safeInsetLeft ?: 0),
            maxOf(i.systemWindowInsetTop, cut?.safeInsetTop ?: 0),
            maxOf(i.systemWindowInsetRight, cut?.safeInsetRight ?: 0),
            maxOf(i.systemWindowInsetBottom, cut?.safeInsetBottom ?: 0))
    }

    private fun show(new: Page) {
        if (new != Page.WEBCAM) stopCamera()
        page = new
        root.removeAllViews()
        root.setBackgroundColor(ui.back)
        keepOn(new == Page.WEBCAM)
        when (new) {
            Page.HOME -> place(home())
            Page.SHARE -> place(share())
            Page.SCAN -> place(scan())
            Page.WEBCAM -> webcam()
        }
    }

    private fun place(view: View) {
        content = view
        root.addView(view, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        pad()
    }

    private fun keepOn(on: Boolean) {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (on) window.addFlags(flag) else window.clearFlags(flag)
    }

    /** At most 520 wide, so that lines stay readable on a tablet or sideways. */
    private fun scrolling(inside: LinearLayout) = ScrollView(this).apply {
        val side = ui.dp(20)
        inside.setPadding(side, side, side, side)
        val width = minOf(ui.dp(520), resources.displayMetrics.widthPixels)
        addView(inside, FrameLayout.LayoutParams(width, WRAP_CONTENT, Gravity.CENTER_HORIZONTAL))
    }

    private fun bar(title: String) = FrameLayout(this).apply {
        addView(ui.label(title, 17f, true),
            FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
        val back = ui.link("‹  Back", ::goBack)
        back.setPadding(ui.dp(20), 0, ui.dp(20), 0)
        addView(back, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
    }

    private fun home(): View = with(ui) {
        val sharing = ShareService.isOn
        val page = column()
        page.add(label("PlugLens", 34f, true), 12)
        page.add(note("What do you want to do?", 16f), 2)
        page.add(card("Webcam", "Use this phone as the camera of your computer", false, !sharing) {
            withPermission(CAMERA) { show(Page.WEBCAM) }
        }, 20)
        page.add(card(
            if (sharing) "Sharing" else "Share screen or sound",
            if (sharing) "Tap to change the options or stop"
            else "Show this phone on your computer, or only play its sound there",
            sharing, true) { show(Page.SHARE) }, 12)

        page.add(label("Connection", 17f, true), 32)
        val pc = pairing
        if (pc == null) {
            page.add(note("Scan the code that PlugLens shows on your computer once. After that it connects by itself over Wi-Fi."), 6)
            page.add(link("Scan the QR code", ::openScanner))
        } else {
            page.add(note("Wi-Fi with ${pc.name}"), 6)
            page.add(row(link("Scan a new code", ::openScanner), link("Forget") {
                Pairing.forget(this@MainActivity)
                pairing = null
                show(Page.HOME)
            }))
        }
        page.add(note("A USB cable works too, if USB debugging is on in the phone's developer options.", 13f), 4)
        page.add(row(link("Help") { browse("") }, link("Privacy") { browse("privacy.html") }), 12)
        scrolling(page)
    }

    private fun browse(file: String) {
        runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(SITE + file))) }
    }

    // MARK: Webcam

    private var picture: SurfaceView? = null
    private var waiting: View? = null
    private var statusText: TextView? = null
    private var live: View? = null
    private var black: View? = null

    private fun webcam() = with(ui) {
        val surface = SurfaceView(this@MainActivity)
        picture = surface
        // The camera picks the size nearest to this.
        surface.holder.setFixedSize(1280, 720)
        surface.holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(holder: SurfaceHolder) = startCamera(holder)
            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
            override fun surfaceDestroyed(holder: SurfaceHolder) {
                camera?.setPreview(null)
            }
        })
        root.addView(surface, FrameLayout.LayoutParams(1, 1, Gravity.CENTER))

        val status = label("Waiting for the computer", 18f, true).apply { gravity = Gravity.CENTER }
        statusText = status
        val help = note("Open PlugLens on your computer. It connects over Wi-Fi, or by cable with USB debugging.", 15f)
        help.gravity = Gravity.CENTER
        val middle = column().apply {
            gravity = Gravity.CENTER
            setPadding(dp(32), 0, dp(32), 0)
            addView(ProgressBar(this@MainActivity), LinearLayout.LayoutParams(dp(36), dp(36)))
            add(status, 20)
            add(help, 10)
            add(link(if (pairing == null) "Scan the QR code" else "Scan a new code", ::openScanner)
                .apply { gravity = Gravity.CENTER; setPadding(0, 0, 0, 0) }, 12)
        }
        val wait = column(bar("Webcam")).apply {
            setBackgroundColor(back)
            isClickable = true
            addView(middle, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        waiting = wait

        // The page is black around the picture, so both need colours that show on black.
        val stop = label("■  Stop", 16f, true, ink).apply {
            gravity = Gravity.CENTER
            minHeight = dp(48)
            setPadding(dp(20), 0, dp(20), 0)
            contentDescription = "Stop"
            pressable(box(Color.WHITE, 24), ::goBack)
        }
        val dot = View(this@MainActivity).apply { background = box(coral, 4) }
        val badge = row().apply {
            background = box(fade(ink, 0.85f), 16, fade(Color.WHITE, 0.25f))
            setPadding(dp(12), dp(7), dp(12), dp(7))
            addView(dot, LinearLayout.LayoutParams(dp(8), dp(8)).apply { marginEnd = dp(6) })
            addView(label("Live", 13f, true, Color.WHITE))
        }
        val top = FrameLayout(this@MainActivity).apply {
            addView(stop, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.START))
            addView(badge, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.END or Gravity.CENTER_VERTICAL))
        }
        val over = column().apply {
            add(top)
            (top.layoutParams as LinearLayout.LayoutParams).setMargins(dp(16), dp(12), dp(16), 0)
        }
        live = over

        val pages = FrameLayout(this@MainActivity)
        pages.addView(over, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        pages.addView(wait, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        place(pages)

        black = View(this@MainActivity).apply {
            setBackgroundColor(Color.BLACK)
            visibility = View.GONE
            // So that a touch in a pocket does not press Stop.
            isClickable = true
        }
        root.addView(black, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        fitPicture()
        setLive(on = false, dimmed = false)
    }

    /** The largest 16:9 that fits, upright or sideways like the phone. */
    private fun fitPicture() = root.post {
        val view = picture ?: return@post
        val (w, h) = root.width to root.height
        val ratio = if (h > w) 9 / 16.0 else 16 / 9.0
        val width = minOf(w.toDouble(), h * ratio)
        view.layoutParams = FrameLayout.LayoutParams(width.toInt(), (width / ratio).toInt(), Gravity.CENTER)
    }

    private fun startCamera(holder: SurfaceHolder) {
        if (!visible || page != Page.WEBCAM) return
        val old = camera
        if (old != null) return old.setPreview(holder.surface)
        val new = CameraSource(this) { on, dimmed -> runOnUiThread { setLive(on, dimmed) } }
        new.setPreview(holder.surface)
        camera = new
        link = Link(Link.CAMERA_SOCKET, 0, pairing, new) { state -> runOnUiThread { showState(state) } }
            .apply { start() }
    }

    private fun stopCamera() {
        link?.stop()
        link = null
        camera?.release()
        camera = null
        picture = null
        brighten(true)
    }

    private fun showState(state: Link.State) {
        statusText?.text = when (state) {
            Link.State.Connected -> "Starting the camera…"
            Link.State.Waiting -> pairing?.let { "Looking for ${it.name}…" } ?: "Waiting for the computer"
            is Link.State.Problem -> state.text
        }
    }

    private fun setLive(on: Boolean, dimmed: Boolean) {
        if (page != Page.WEBCAM) return
        waiting?.visibility = if (on) View.GONE else View.VISIBLE
        live?.visibility = if (on) View.VISIBLE else View.GONE
        root.setBackgroundColor(if (on) Color.BLACK else ui.back)
        black?.visibility = if (on && dimmed) View.VISIBLE else View.GONE
        brighten(!(on && dimmed))
    }

    private fun brighten(on: Boolean) {
        window.attributes = window.attributes.apply {
            screenBrightness = if (on) WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE else 0f
        }
    }

    // MARK: Sharing

    private fun share(): View = with(ui) {
        val sharing = ShareService.isOn
        val options = ShareOptions.load(this@MainActivity)
        fun change(new: ShareOptions, redraw: Boolean = true) {
            new.save(this@MainActivity)
            ShareService.optionsChanged()
            if (redraw) show(Page.SHARE)
        }

        val page = column()
        page.add(label("What to share", 16f, true))
        page.add(choice(ShareOptions.Content.entries, options.content, { it.title }) { change(options.copy(content = it)) }, 8)
        if (options.hasSound) {
            page.add(switch("Hear it only on the computer",
                "Turns this phone's volume to zero while it shares. Some apps do not allow sharing their sound.",
                options.silent) { change(ShareOptions.load(this@MainActivity).copy(silent = it), redraw = false) }, 16)
        }
        if (options.hasPicture) {
            page.add(label("Quality", 16f, true), 20)
            page.add(choice(ShareOptions.Quality.entries, options.quality, { it.title }) { change(options.copy(quality = it)) }, 8)
            page.add(note(options.quality.hint, 13f), 6)
            page.add(switch("Smooth motion", "60 pictures per second instead of 30", options.smooth) {
                change(ShareOptions.load(this@MainActivity).copy(smooth = it), redraw = false)
            }, 12)
        }
        val state = ShareService.state
        page.add(note(when {
            !sharing && options.hasPicture ->
                "Open PlugLens on your computer first. Everything on the screen is shown, also notifications."
            !sharing -> "Open PlugLens on your computer first. Android calls it recording the screen, but PlugLens sends only the sound."
            state is Link.State.Problem -> state.text
            state == Link.State.Waiting -> "Waiting for the computer. Open PlugLens there."
            options.hasPicture -> "Your screen is on the computer. You can open other apps now."
            else -> "Your sound is on the computer, without the screen. You can open other apps now."
        }), 20)

        val words = when {
            sharing -> "Stop sharing"
            options.hasPicture -> "Share the screen"
            else -> "Share the sound"
        }
        val button = mainButton(words) { if (sharing) ShareService.stop(this@MainActivity) else askToShare(options) }
        column(bar("Share screen or sound")).apply {
            addView(scrolling(page), LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            add(button)
            (button.layoutParams as LinearLayout.LayoutParams).setMargins(dp(20), dp(8), dp(20), dp(16))
        }
    }

    private fun askToShare(options: ShareOptions) {
        val asked = buildList {
            if (options.hasSound) add(RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 33) add(POST_NOTIFICATIONS)
        }.filter { checkSelfPermission(it) != PERMISSION_GRANTED }
        if (asked.isEmpty()) return askForScreen()
        next = {
            if (options.content == ShareOptions.Content.SOUND && checkSelfPermission(RECORD_AUDIO) != PERMISSION_GRANTED) {
                refused("PlugLens cannot share the sound", "Android asks for the microphone permission for this. PlugLens does not use the microphone.")
            } else {
                askForScreen()
            }
        }
        requestPermissions(asked.toTypedArray(), PERMISSION)
    }

    @Suppress("DEPRECATION") // The replacement is an extra library.
    private fun askForScreen() =
        startActivityForResult(getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent(), SCREEN)

    @Deprecated("The replacement is an extra library")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request == SCREEN && result == RESULT_OK && data != null) ShareService.start(this, data)
    }

    // MARK: Permissions

    private var next: (() -> Unit)? = null

    private fun withPermission(name: String, action: () -> Unit) {
        if (checkSelfPermission(name) == PERMISSION_GRANTED) return action()
        next = {
            if (checkSelfPermission(name) == PERMISSION_GRANTED) action()
            else refused("PlugLens cannot use the camera", "Allow the camera for PlugLens in the phone's settings.")
        }
        requestPermissions(arrayOf(name), PERMISSION)
    }

    override fun onRequestPermissionsResult(request: Int, names: Array<String>, results: IntArray) {
        next?.invoke()
        next = null
    }

    private fun refused(title: String, text: String) {
        android.app.AlertDialog.Builder(this).setTitle(title).setMessage(text)
            .setPositiveButton("Settings") { _, _ ->
                val page = Uri.fromParts("package", packageName, null)
                startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, page))
            }
            .setNegativeButton("Cancel", null).show()
    }

    // MARK: Scanner

    private fun openScanner() = withPermission(CAMERA) {
        before = page
        show(Page.SCAN)
    }

    private fun scan(): View = with(ui) {
        val surface = SurfaceView(this@MainActivity)
        surface.holder.setFixedSize(1280, 720)
        val hint = note("On the computer, click Wi-Fi in PlugLens and point this phone at the code.", 15f)
        hint.gravity = Gravity.CENTER
        surface.holder.addCallback(object : SurfaceHolder.Callback {
            private var scanner: Scanner? = null

            override fun surfaceCreated(holder: SurfaceHolder) {
                scanner = Scanner(this@MainActivity, holder.surface) { text -> runOnUiThread { found(text, hint) } }
            }

            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}

            override fun surfaceDestroyed(holder: SurfaceHolder) {
                scanner?.close()
                scanner = null
            }
        })
        val frame = FrameLayout(this@MainActivity).apply {
            addView(surface, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER))
            addOnLayoutChangeListener { _, l, t, r, b, _, _, _, _ ->
                val (w, h) = r - l to b - t
                val ratio = if (root.height > root.width) 9 / 16.0 else 16 / 9.0
                val width = minOf(w.toDouble(), h * ratio).toInt()
                if (surface.layoutParams.width != width) {
                    post { surface.layoutParams = FrameLayout.LayoutParams(width, (width / ratio).toInt(), Gravity.CENTER) }
                }
            }
        }
        column(bar("Scan the code")).apply {
            addView(frame, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            hint.setPadding(dp(24), dp(16), dp(24), dp(20))
            add(hint)
        }
    }

    private fun found(text: String, hint: TextView) {
        if (page != Page.SCAN) return
        val new = Pairing.parse(text)
        if (new == null) {
            hint.text = "This is not the code of PlugLens. In PlugLens on the computer, click Wi-Fi."
            return
        }
        new.save(this)
        pairing = new
        show(before)
    }

    private companion object {
        /** Help, and the privacy policy that the store wants to see in the app. */
        const val SITE = "https://youssef3id.github.io/pluglens-site/"
        const val PERMISSION = 1
        const val SCREEN = 2
    }
}
