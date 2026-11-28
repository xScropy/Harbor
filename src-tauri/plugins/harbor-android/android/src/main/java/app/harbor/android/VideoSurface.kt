package app.harbor.android

import android.content.Context
import android.view.Surface
import android.view.SurfaceHolder

/**
 * Hands the video surface to the mpv session in libharbor_lib.so.
 *
 * mpv takes the Surface as its `wid` and renders into it directly, the way
 * mpv-android's BaseMPVView does, so these calls must keep mpv's ordering: the
 * VO is switched off before the surface goes away, and switched back on once a
 * new one exists.
 */
object VideoSurface : SurfaceHolder.Callback {
    @JvmStatic external fun nativeInit(context: Context)

    @JvmStatic external fun nativeSurfaceCreated(surface: Surface)

    @JvmStatic external fun nativeSurfaceChanged(width: Int, height: Int)

    @JvmStatic external fun nativeSurfaceDestroyed()

    @JvmStatic external fun nativePipChanged(active: Boolean)

    override fun surfaceCreated(holder: SurfaceHolder) {
        nativeSurfaceCreated(holder.surface)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        nativeSurfaceChanged(width, height)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        nativeSurfaceDestroyed()
    }
}
