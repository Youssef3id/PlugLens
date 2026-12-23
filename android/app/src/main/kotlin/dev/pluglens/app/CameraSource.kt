package dev.pluglens.app

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Rect
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics as Trait
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata as Value
import android.hardware.camera2.CaptureRequest as Request
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.hardware.camera2.params.ColorSpaceTransform
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.RggbChannelVector
import android.hardware.camera2.params.SessionConfiguration
import android.media.MediaCodec
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.PowerManager
import android.util.Range
import android.view.OrientationEventListener
import android.view.Surface
import kotlin.math.min
import kotlin.math.roundToInt

/** Captures one of the cameras and compresses it. */
class CameraSource(
    private val context: Context,
    /** Called on a private thread when the picture starts or stops, and with what the PC asks of the screen. */
    private val onChange: (on: Boolean, dimmed: Boolean) -> Unit,
) : Source {
    /** `baseZoom` is below 1 where one camera of the system covers several lenses. */
    private class Lens(val id: String, val name: String, val camera: String, val traits: Trait, val baseZoom: Float = 1f) {
        val modes: List<Mode> by lazy { Mode.all.filter { fpsRange(traits, it) != null && Encoder.supports(it) } }

        fun can(capability: Int) =
            traits[Trait.REQUEST_AVAILABLE_CAPABILITIES]?.contains(capability) == true

        val nearest = traits[Trait.LENS_INFO_MINIMUM_FOCUS_DISTANCE] ?: 0f
        val canExpose = can(Value.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR)
        val canFocus = canExpose && nearest > 0 &&
            traits[Trait.CONTROL_AF_AVAILABLE_MODES]?.contains(Value.CONTROL_AF_MODE_OFF) == true
        val whiteBalance = (traits[Trait.SENSOR_COLOR_TRANSFORM2] ?: traits[Trait.SENSOR_COLOR_TRANSFORM1])
            ?.takeIf { can(Value.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_POST_PROCESSING) }
            ?.let { m -> WhiteBalance(DoubleArray(9) { m.getElement(it % 3, it / 3).toDouble() }) }
        val maxZoom: Double
            get() {
                val top = if (Build.VERSION.SDK_INT >= 30) traits[Trait.CONTROL_ZOOM_RATIO_RANGE]?.upper else null
                return min(10.0, ((top ?: traits[Trait.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM] ?: 1f) / baseZoom).toDouble())
            }
    }

    private data class Setup(val lens: String, val mode: Mode, val preview: Surface?)

    private val manager = context.getSystemService(CameraManager::class.java)
    private val thread = HandlerThread("camera", Thread.MAX_PRIORITY).apply { start() }
    /** Owns everything below. */
    private val handler = Handler(thread.looper)
    private val lenses by lazy { findLenses() }

    @Volatile private var settings = CameraSettings()
    override val mbps get() = settings.bitrateMbps
    override val fps get() = settings.mode.fps

    private var out: Output? = null
    private var preview: Surface? = null
    /** What the camera was opened for. A change means opening it again. */
    private var setup: Setup? = null
    /** Tells late answers of an earlier `open` apart. */
    private var attempt = 0
    private var device: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var encoder: Encoder? = null
    private var encoderMode: Mode? = null
    private var bitrate = 10_000_000
    private var result: TotalCaptureResult? = null
    /** How the phone is held, in degrees clockwise: 270 or 90, the two landscape ways. */
    private var side = 270

    private val tilt = object : OrientationEventListener(context) {
        // The webcam is always landscape, so upright positions keep the last landscape one.
        override fun onOrientationChanged(degrees: Int) {
            when (degrees) {
                in 55..125 -> side = 90
                in 235..305 -> side = 270
            }
        }
    }

    // MARK: From other threads

    override fun start(out: Output, sound: Boolean) = post {
        this.out = out
        tilt.enable()
        refresh()
        handler.removeCallbacks(report)
        handler.postDelayed(report, 400)
    }

    override fun stop() = post(::halt)

    override fun control(settings: CameraSettings) {
        this.settings = settings
        post { if (out != null) refresh() }
    }

    override fun pause(on: Boolean) = post { encoder?.pause(on) }

    override fun limitBitrate(bitrate: Int) = post {
        this.bitrate = bitrate
        encoder?.setBitrate(bitrate)
    }

    /** Waits until the camera no longer draws on the old one, because Android destroys it next. */
    fun setPreview(surface: Surface?) {
        val done = java.util.concurrent.CountDownLatch(1)
        post {
            preview = surface
            if (surface == null && setup?.preview != null) closeCamera()
            done.countDown()
            if (out != null) refresh()
        }
        if (surface == null) done.await(1, java.util.concurrent.TimeUnit.SECONDS)
    }

    fun release() {
        post(::halt)
        thread.quitSafely()
    }

    private fun post(action: () -> Unit) {
        handler.post(action)
    }

    // MARK: Opening

    private fun halt() {
        out = null
        handler.removeCallbacks(report)
        tilt.disable()
        closeCamera()
        encoder?.close()
        encoder = null
        onChange(false, false)
    }

    private fun closeCamera() {
        attempt++
        setup = null
        session = null
        result = null
        device?.close()
        device = null
    }

    private fun fail(text: String) {
        val out = out
        halt()
        out?.problem(text)
    }

    private fun findLenses(): List<Lens> {
        val all = manager.cameraIdList.map { it to manager.getCameraCharacteristics(it) }.filter { (_, traits) ->
            traits[Trait.REQUEST_AVAILABLE_CAPABILITIES]
                ?.contains(Value.REQUEST_AVAILABLE_CAPABILITIES_BACKWARD_COMPATIBLE) == true
        }
        val back = all.filter { it.second[Trait.LENS_FACING] == Value.LENS_FACING_BACK }
        val front = all.firstOrNull { it.second[Trait.LENS_FACING] == Value.LENS_FACING_FRONT }
        /** Grows with how far the lens looks. */
        fun reach(traits: Trait): Float {
            val length = traits[Trait.LENS_INFO_AVAILABLE_FOCAL_LENGTHS]?.minOrNull() ?: return 1f
            return length / (traits[Trait.SENSOR_INFO_PHYSICAL_SIZE]?.width ?: return 1f)
        }
        return buildList {
            back.firstOrNull()?.let { (id, traits) ->
                val widest = if (Build.VERSION.SDK_INT >= 30) traits[Trait.CONTROL_ZOOM_RATIO_RANGE]?.lower ?: 1f else 1f
                val others = back.drop(1).sortedBy { reach(it.second) }
                val wider = others.firstOrNull { reach(it.second) < reach(traits) * 0.8f }
                if (widest < 0.9f) add(Lens("ultrawide", "Ultra wide", id, traits, widest))
                else if (wider != null) add(Lens("ultrawide", "Ultra wide", wider.first, wider.second))
                add(Lens("wide", "Main", id, traits))
                others.lastOrNull { reach(it.second) > reach(traits) * 1.5f }
                    ?.let { add(Lens("tele", "Telephoto", it.first, it.second)) }
            }
            front?.let { (id, traits) -> add(Lens("front", "Front", id, traits)) }
        }
    }

    private fun lens(): Lens? = lenses.run {
        firstOrNull { it.id == settings.lens } ?: firstOrNull { it.id == "wide" } ?: firstOrNull()
    }

    /** What this lens can do that is closest to what was asked. */
    private fun mode(lens: Lens): Mode? =
        listOf(settings.mode, Mode("1080p", 30), Mode("720p", 30)).firstOrNull { it in lens.modes }
            ?: lens.modes.lastOrNull()

    /** Brings the camera in line with `settings` and `preview`. */
    private fun refresh() {
        try {
            val lens = lens() ?: return fail("No camera found")
            val mode = mode(lens) ?: return fail("This camera has no usable video mode")
            onChange(true, settings.dimScreen)
            val wanted = Setup(lens.id, mode, preview)
            if (wanted == setup) return sendRequest()
            if (encoder == null || encoderMode != mode) {
                closeCamera()
                encoder?.close()
                encoder = Encoder(mode.width, mode.height, mode.fps, bitrate, false, handler, ::frame, ::fail)
                encoderMode = mode
            }
            open(wanted, lens)
        } catch (e: Exception) {
            fail(explain(e))
        }
    }

    private fun explain(e: Exception) = when (e) {
        is SecurityException -> "Camera access is off. Allow it for PlugLens in the phone's settings."
        is CameraAccessException -> "Another app is using the camera, or it is not ready"
        else -> "Camera problem: ${e.message}"
    }

    @SuppressLint("MissingPermission") // `refresh` handles a refusal.
    private fun open(wanted: Setup, lens: Lens) {
        closeCamera()
        setup = wanted
        val mine = attempt
        manager.openCamera(lens.camera, object : CameraDevice.StateCallback() {
            override fun onOpened(camera: CameraDevice) {
                if (mine != attempt) return camera.close()
                device = camera
                try {
                    configure(camera, wanted.preview, mine)
                } catch (e: Exception) {
                    fail(explain(e))
                }
            }

            override fun onDisconnected(camera: CameraDevice) {
                camera.close()
                if (mine == attempt) fail("Another app has taken the camera")
            }

            override fun onError(camera: CameraDevice, error: Int) {
                camera.close()
                if (mine == attempt) fail("The camera stopped (error $error)")
            }
        }, handler)
    }

    private fun configure(camera: CameraDevice, preview: Surface?, mine: Int) {
        if (preview != null) previewWorks = true
        val surfaces = listOfNotNull(encoder?.surface, preview?.takeIf { it.isValid })
        camera.createCaptureSession(SessionConfiguration(
            SessionConfiguration.SESSION_REGULAR, surfaces.map(::OutputConfiguration), handler::post,
            object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(new: CameraCaptureSession) {
                    if (mine != attempt) return
                    session = new
                    sendRequest()
                }

                override fun onConfigureFailed(failed: CameraCaptureSession) {
                    if (mine != attempt) return
                    // Some phones cannot do the largest sizes and show them too.
                    previewWorks = false
                    if (preview != null) configure(camera, null, mine) else fail("This camera refused the video mode")
                }
            }))
    }

    private fun frame(data: ByteArray, keyframe: Boolean, time: Long) {
        val traits = lens()?.traits ?: return
        val sensor = traits[Trait.SENSOR_ORIENTATION] ?: 90
        val front = traits[Trait.LENS_FACING] == Value.LENS_FACING_FRONT
        val degrees = (sensor + (if (front) -side else side) + 360) % 360
        out?.video(data, keyframe, time, degrees / 90)
    }

    // MARK: Controls

    private fun sendRequest() {
        val session = session ?: return
        val (lens, mode, s) = Triple(lens() ?: return, setup?.mode ?: return, settings)
        val request = session.device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD)
        // The same surfaces as in `configure`.
        encoder?.surface?.let(request::addTarget)
        setup?.preview?.takeIf { it.isValid && previewWorks }?.let(request::addTarget)

        fpsRange(lens.traits, mode)?.let { request[Request.CONTROL_AE_TARGET_FPS_RANGE] = it }
        zoom(request, lens, s.zoom.coerceIn(1.0, maxOf(1.0, lens.maxZoom)).toFloat())

        if (!s.autoFocus && lens.canFocus) {
            request[Request.CONTROL_AF_MODE] = Value.CONTROL_AF_MODE_OFF
            request[Request.LENS_FOCUS_DISTANCE] = lens.nearest * (1 - s.focus.coerceIn(0.0, 1.0)).toFloat()
        } else if (lens.traits[Trait.CONTROL_AF_AVAILABLE_MODES]
                ?.contains(Value.CONTROL_AF_MODE_CONTINUOUS_VIDEO) == true) {
            request[Request.CONTROL_AF_MODE] = Value.CONTROL_AF_MODE_CONTINUOUS_VIDEO
        }

        if (!s.autoExposure && lens.canExpose) {
            request[Request.CONTROL_AE_MODE] = Value.CONTROL_AE_MODE_OFF
            request[Request.SENSOR_SENSITIVITY] = s.iso.coerceIn(isoRange(lens)).roundToInt()
            request[Request.SENSOR_EXPOSURE_TIME] = (s.shutterUs.coerceIn(shutterRange(lens, mode)) * 1000).toLong()
            request[Request.SENSOR_FRAME_DURATION] = 1_000_000_000L / mode.fps
        } else {
            val step = lens.traits[Trait.CONTROL_AE_COMPENSATION_STEP]?.toFloat() ?: 0f
            val range = lens.traits[Trait.CONTROL_AE_COMPENSATION_RANGE]
            if (step > 0 && range != null) {
                request[Request.CONTROL_AE_EXPOSURE_COMPENSATION] = range.clamp((s.exposureBias / step).roundToInt())
            }
        }

        val balance = lens.whiteBalance
        val transform = colours
        if (!s.autoWhiteBalance && balance != null && transform != null) {
            val (red, green, blue) = balance.gains(s.temperature, s.tint)
            request[Request.CONTROL_AWB_MODE] = Value.CONTROL_AWB_MODE_OFF
            request[Request.COLOR_CORRECTION_MODE] = Value.COLOR_CORRECTION_MODE_TRANSFORM_MATRIX
            request[Request.COLOR_CORRECTION_TRANSFORM] = transform
            request[Request.COLOR_CORRECTION_GAINS] =
                RggbChannelVector(red.toFloat(), green.toFloat(), green.toFloat(), blue.toFloat())
        }

        if (s.torch > 0 && hasTorch(lens)) request[Request.FLASH_MODE] = Value.FLASH_MODE_TORCH
        if (canStabilize(lens)) {
            request[Request.CONTROL_VIDEO_STABILIZATION_MODE] =
                if (s.stabilization == "off") Value.CONTROL_VIDEO_STABILIZATION_MODE_OFF
                else Value.CONTROL_VIDEO_STABILIZATION_MODE_ON
        }
        try {
            session.setRepeatingRequest(request.build(), watch, handler)
        } catch (e: CameraAccessException) {
            fail(explain(e))
        } catch (_: IllegalStateException) {
            // It was closed a moment ago; the answer to that is on its way.
        }
    }

    /** Whether the preview is part of `session`. False after the phone refused to show a mode and send it at once. */
    private var previewWorks = true

    /** How this sensor's colours become normal ones, learned while white balance is automatic. */
    private var colours: ColorSpaceTransform? = null

    private val watch = object : CameraCaptureSession.CaptureCallback() {
        override fun onCaptureCompleted(session: CameraCaptureSession, request: Request, new: TotalCaptureResult) {
            result = new
            val learned = new[CaptureResult.COLOR_CORRECTION_TRANSFORM] ?: return
            if (request[Request.CONTROL_AWB_MODE] == Value.CONTROL_AWB_MODE_OFF) return
            val first = colours == null
            colours = learned
            // The PC may have asked for a temperature before the first picture.
            if (first && !settings.autoWhiteBalance) sendRequest()
        }
    }

    private fun zoom(request: Request.Builder, lens: Lens, zoom: Float) {
        if (Build.VERSION.SDK_INT >= 30 && lens.traits[Trait.CONTROL_ZOOM_RATIO_RANGE] != null) {
            request[Request.CONTROL_ZOOM_RATIO] = zoom * lens.baseZoom
            return
        }
        val full = lens.traits[Trait.SENSOR_INFO_ACTIVE_ARRAY_SIZE] ?: return
        val (w, h) = (full.width() / zoom).toInt() to (full.height() / zoom).toInt()
        val (x, y) = (full.width() - w) / 2 to (full.height() - h) / 2
        request[Request.SCALER_CROP_REGION] = Rect(x, y, x + w, y + h)
    }

    private fun hasTorch(lens: Lens) = lens.traits[Trait.FLASH_INFO_AVAILABLE] == true

    private fun canStabilize(lens: Lens) = lens.traits[Trait.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES]
        ?.contains(Value.CONTROL_VIDEO_STABILIZATION_MODE_ON) == true

    private fun isoRange(lens: Lens) = lens.traits[Trait.SENSOR_INFO_SENSITIVITY_RANGE]
        ?.let { it.lower.toDouble()..it.upper.toDouble() } ?: 100.0..100.0

    /** A shutter slower than one frame would lower the frame rate. */
    private fun shutterRange(lens: Lens, mode: Mode): ClosedRange<Double> {
        val slowest = 1e6 / mode.fps
        val range = lens.traits[Trait.SENSOR_INFO_EXPOSURE_TIME_RANGE] ?: return slowest..slowest
        return min(range.lower / 1e3, slowest)..min(range.upper / 1e3, slowest)
    }

    // MARK: Reports

    private val report = object : Runnable {
        override fun run() {
            val out = out ?: return
            info()?.let { out.info(it.json()) }
            handler.postDelayed(this, 400)
        }
    }

    private fun info(): CameraInfo? {
        val (lens, mode, now) = Triple(lens() ?: return null, setup?.mode ?: return null, result ?: return null)
        val step = lens.traits[Trait.CONTROL_AE_COMPENSATION_STEP]?.toDouble() ?: 0.0
        val bias = lens.traits[Trait.CONTROL_AE_COMPENSATION_RANGE]
        val gains = now[CaptureResult.COLOR_CORRECTION_GAINS]
        val (kelvin, tint) = gains?.let {
            val green = (it.greenEven + it.greenOdd) / 2.0
            lens.whiteBalance?.describe(WhiteBalance.Gains(it.red.toDouble(), green, it.blue.toDouble()))
        } ?: (5000.0 to 0.0)
        val shutter = shutterRange(lens, mode)
        return CameraInfo(
            lenses = lenses.map { it.id to it.name },
            modes = lens.modes,
            mode = mode,
            stabilizations = if (canStabilize(lens)) listOf("off", "standard") else listOf("off"),
            lens = lens.id,
            maxZoom = lens.maxZoom,
            canFocus = lens.canFocus,
            canExpose = lens.canExpose,
            canSetWhiteBalance = lens.whiteBalance != null,
            hasTorch = hasTorch(lens),
            iso = isoRange(lens),
            shutterUs = shutter,
            bias = maxOf(-4.0, (bias?.lower ?: 0) * step)..min(4.0, (bias?.upper ?: 0) * step),
            focusNow = if (lens.canFocus) (1.0 - (now[CaptureResult.LENS_FOCUS_DISTANCE] ?: 0f) / lens.nearest).coerceIn(0.0, 1.0) else 1.0,
            isoNow = (now[CaptureResult.SENSOR_SENSITIVITY] ?: 100).toDouble(),
            shutterNow = now[CaptureResult.SENSOR_EXPOSURE_TIME]?.let { it / 1e3 } ?: shutter.endInclusive,
            temperature = kelvin,
            tint = tint,
            heat = when (context.getSystemService(PowerManager::class.java).currentThermalStatus) {
                PowerManager.THERMAL_STATUS_NONE -> 0
                PowerManager.THERMAL_STATUS_LIGHT -> 1
                PowerManager.THERMAL_STATUS_MODERATE -> 2
                else -> 3
            },
            bitrateMbps = bitrate / 1e6,
        )
    }

    private companion object {
        /** How to run this camera at exactly the frame rate of `mode`; null if it cannot. */
        fun fpsRange(traits: Trait, mode: Mode): Range<Int>? {
            val sizes = traits[Trait.SCALER_STREAM_CONFIGURATION_MAP] ?: return null
            val target = MediaCodec::class.java
            val size = sizes.getOutputSizes(target)?.firstOrNull { it.width == mode.width && it.height == mode.height }
                ?: return null
            // A little room for rounding.
            if (sizes.getOutputMinFrameDuration(target, size) > 1_020_000_000L / mode.fps) return null
            return traits[Trait.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES]
                ?.filter { it.upper == mode.fps }?.maxByOrNull { it.lower }
        }
    }
}
