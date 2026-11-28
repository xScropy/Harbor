package app.harbor.android

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.Context
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.net.wifi.WifiManager
import android.os.Build
import android.util.Log
import android.util.Rational
import android.view.SurfaceView
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

@InvokeArg
class FlagArgs {
    var enabled: Boolean = false
}

@InvokeArg
class MulticastArgs {
    var enabled: Boolean = false
    var holder: String = "default"
}

@InvokeArg
class OrientationArgs {
    var mode: String = "auto"
}

@InvokeArg
class PipArgs {
    var width: Int = 16
    var height: Int = 9
}

@TauriPlugin
class HarborPlugin(private val activity: Activity) : Plugin(activity) {
    private var multicastLock: WifiManager.MulticastLock? = null
    // Cast scans and LAN advertising overlap; the lock is held while any holder wants it.
    private val multicastHolders = mutableSetOf<String>()
    private var inPip = false

    override fun load(webView: WebView) {
        VideoSurface.nativeInit(activity.applicationContext)
        // The page is opaque everywhere except the player, which clears its
        // background so the surface below shows through. Desktop does the same
        // with a transparent webview over the mpv window.
        webView.setBackgroundColor(Color.TRANSPARENT)
        val parent = webView.parent as? ViewGroup
        if (parent == null) {
            Log.e(TAG, "webview has no parent; video surface not installed")
            return
        }
        val surface = SurfaceView(activity)
        surface.holder.addCallback(VideoSurface)
        parent.addView(
            surface,
            0,
            ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
    }

    @Command
    fun setFullscreen(invoke: Invoke) {
        val args = invoke.parseArgs(FlagArgs::class.java)
        activity.runOnUiThread {
            val window = activity.window
            val controller = WindowCompat.getInsetsController(window, window.decorView)
            WindowCompat.setDecorFitsSystemWindows(window, !args.enabled)
            if (args.enabled) {
                controller.systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                controller.hide(WindowInsetsCompat.Type.systemBars())
            } else {
                controller.show(WindowInsetsCompat.Type.systemBars())
            }
            invoke.resolve()
        }
    }

    @Command
    fun setOrientation(invoke: Invoke) {
        val args = invoke.parseArgs(OrientationArgs::class.java)
        activity.runOnUiThread {
            activity.requestedOrientation = when (args.mode) {
                "landscape" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                "portrait" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
                else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            }
            invoke.resolve()
        }
    }

    @Command
    fun keepScreenOn(invoke: Invoke) {
        val args = invoke.parseArgs(FlagArgs::class.java)
        activity.runOnUiThread {
            if (args.enabled) {
                activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
            invoke.resolve()
        }
    }

    @Command
    fun enterPip(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            invoke.reject("picture-in-picture needs Android 8")
            return
        }
        val args = invoke.parseArgs(PipArgs::class.java)
        activity.runOnUiThread {
            try {
                val params = PictureInPictureParams.Builder()
                    .setAspectRatio(clampAspect(args.width, args.height))
                    .build()
                if (activity.enterPictureInPictureMode(params)) {
                    invoke.resolve()
                } else {
                    invoke.reject("picture-in-picture refused")
                }
            } catch (e: Exception) {
                invoke.reject(e.message ?: "picture-in-picture failed")
            }
        }
    }

    @Command
    fun setMulticastLock(invoke: Invoke) {
        val args = invoke.parseArgs(MulticastArgs::class.java)
        try {
            synchronized(multicastHolders) {
                if (args.enabled) {
                    multicastHolders.add(args.holder)
                } else {
                    multicastHolders.remove(args.holder)
                }
                if (multicastHolders.isNotEmpty()) {
                    val lock = multicastLock ?: run {
                        val wifi = activity.applicationContext
                            .getSystemService(Context.WIFI_SERVICE) as WifiManager
                        wifi.createMulticastLock("harbor-discovery").apply {
                            setReferenceCounted(false)
                        }
                    }
                    if (!lock.isHeld) lock.acquire()
                    multicastLock = lock
                } else {
                    multicastLock?.let { if (it.isHeld) it.release() }
                }
            }
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "multicast lock failed")
        }
    }

    // Plugin has no picture-in-picture callback, but entering PiP pauses the
    // activity and expanding it back resumes it, so both edges are observed.
    private fun reportPip() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) return
        val now = activity.isInPictureInPictureMode
        if (now != inPip) {
            inPip = now
            VideoSurface.nativePipChanged(now)
        }
    }

    override fun onPause(activity: AppCompatActivity) = reportPip()

    override fun onResume(activity: AppCompatActivity) = reportPip()

    override fun onStop(activity: AppCompatActivity) = reportPip()

    override fun onDestroy(activity: AppCompatActivity) {
        multicastLock?.let { if (it.isHeld) it.release() }
        multicastLock = null
    }

    companion object {
        private const val TAG = "harbor"

        // Android rejects ratios outside 1:2.39 .. 2.39:1 with an exception.
        private fun clampAspect(width: Int, height: Int): Rational {
            if (width <= 0 || height <= 0) return Rational(16, 9)
            val ratio = width.toDouble() / height.toDouble()
            return when {
                ratio > 2.39 -> Rational(239, 100)
                ratio < 1 / 2.39 -> Rational(100, 239)
                else -> Rational(width, height)
            }
        }
    }
}
