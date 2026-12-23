package dev.pluglens.app

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Handler
import android.os.IBinder
import android.os.Looper

/** Shares the screen while other apps are open. Android shows its notification all the time. */
class ShareService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private var projection: MediaProjection? = null
    private var source: ScreenSource? = null
    private var link: Link? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        @Suppress("DEPRECATION")
        val permission = intent?.getParcelableExtra<Intent>(PERMISSION)
        if (permission == null || projection != null) {
            if (intent?.action == STOP || projection == null) stopSelf()
            return START_NOT_STICKY
        }
        startForeground(1, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        val new = getSystemService(MediaProjectionManager::class.java)
            .getMediaProjection(Activity.RESULT_OK, permission)
        if (new == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        val screen = ScreenSource(this, new)
        new.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() = stopSelf()
            override fun onCapturedContentResize(width: Int, height: Int) = screen.resized(width, height)
        }, main)
        projection = new
        source = screen
        running = this
        link = Link(Link.SCREEN_SOCKET, Packet.SCREEN, Pairing.load(this), screen) { state ->
            main.post {
                Companion.state = state
                listener?.invoke()
            }
        }.apply { start() }
        listener?.invoke()
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        link?.stop()
        source?.release()
        projection?.stop()
        if (running === this) running = null
        listener?.invoke()
    }

    private fun notification(): Notification {
        val channel = NotificationChannel("share", "Sharing the screen", NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val stop = PendingIntent.getService(
            this, 1, Intent(this, ShareService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, "share")
            .setSmallIcon(R.drawable.ic_live)
            .setContentTitle("Sharing with your computer")
            .setContentIntent(open)
            .setOngoing(true)
            .setColor(getColor(R.color.coral))
            .addAction(Notification.Action.Builder(
                Icon.createWithResource(this, R.drawable.ic_live), "Stop", stop).build())
            .build()
    }

    companion object {
        private const val STOP = "stop"
        private const val PERMISSION = "permission"

        /** The page that shows whether it runs. All of this is used on the main thread only. */
        var listener: (() -> Unit)? = null
        var state: Link.State = Link.State.Waiting
            private set
        private var running: ShareService? = null
        val isOn get() = running != null

        fun start(context: Context, permission: Intent) {
            state = Link.State.Waiting
            context.startForegroundService(
                Intent(context, ShareService::class.java).putExtra(PERMISSION, permission))
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, ShareService::class.java))
        }

        fun optionsChanged() {
            running?.source?.optionsChanged()
        }
    }
}
