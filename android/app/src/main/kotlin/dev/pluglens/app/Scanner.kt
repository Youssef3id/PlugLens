package dev.pluglens.app

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import com.google.zxing.BinaryBitmap
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader

/** Shows the back camera on `preview` and calls `onText` for every QR code it sees. */
class Scanner(context: Context, private val preview: Surface, private val onText: (String) -> Unit) {
    private val manager = context.getSystemService(CameraManager::class.java)
    private val thread = HandlerThread("scan").apply { start() }
    private val handler = Handler(thread.looper)
    private val reader = ImageReader.newInstance(1280, 720, ImageFormat.YUV_420_888, 2)
    private var camera: CameraDevice? = null
    private var closed = false

    init {
        reader.setOnImageAvailableListener({ look() }, handler)
        handler.post { runCatching { open() } }
    }

    @SuppressLint("MissingPermission") // Asked for before this page opens.
    private fun open() {
        val back = manager.cameraIdList.firstOrNull {
            manager.getCameraCharacteristics(it)[CameraCharacteristics.LENS_FACING] == CameraMetadata.LENS_FACING_BACK
        } ?: manager.cameraIdList.firstOrNull() ?: return
        manager.openCamera(back, object : CameraDevice.StateCallback() {
            override fun onOpened(new: CameraDevice) {
                if (closed) return new.close()
                camera = new
                runCatching { configure(new) }
            }

            override fun onDisconnected(old: CameraDevice) = old.close()
            override fun onError(old: CameraDevice, error: Int) = old.close()
        }, handler)
    }

    private fun configure(camera: CameraDevice) {
        val surfaces = listOf(preview, reader.surface)
        camera.createCaptureSession(SessionConfiguration(
            SessionConfiguration.SESSION_REGULAR, surfaces.map(::OutputConfiguration), handler::post,
            object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(session: CameraCaptureSession) {
                    if (closed) return
                    val request = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
                    surfaces.forEach(request::addTarget)
                    request[CaptureRequest.CONTROL_AF_MODE] = CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE
                    runCatching { session.setRepeatingRequest(request.build(), null, handler) }
                }

                override fun onConfigureFailed(session: CameraCaptureSession) {}
            }))
    }

    private fun look() {
        val image = reader.acquireLatestImage() ?: return
        val (width, height, row) = Triple(image.width, image.height, image.planes[0].rowStride)
        val light = image.planes[0].buffer.let { buffer -> ByteArray(buffer.remaining()).also(buffer::get) }
        image.close()
        // The last row may be shorter than the others.
        val full = if (light.size < row * height) light.copyOf(row * height) else light
        read(full, row, width, height)?.let(onText)
    }

    /** Waits until the camera no longer draws on `preview`, because Android destroys it next. */
    fun close() {
        val done = java.util.concurrent.CountDownLatch(1)
        handler.post {
            closed = true
            camera?.close()
            reader.close()
            done.countDown()
        }
        done.await(1, java.util.concurrent.TimeUnit.SECONDS)
        thread.quitSafely()
    }

    companion object {
        /** The text of a QR code in a grey picture, turned any way. */
        fun read(light: ByteArray, row: Int, width: Int, height: Int): String? {
            val picture = PlanarYUVLuminanceSource(light, row, height, 0, 0, width, height, false)
            return try {
                QRCodeReader().decode(BinaryBitmap(HybridBinarizer(picture))).text
            } catch (_: ReaderException) {
                null
            }
        }
    }
}
