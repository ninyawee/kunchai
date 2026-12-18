package org.saacoop.kunchai

import android.app.Instrumentation
import android.content.Intent
import android.os.Build
import android.view.Gravity
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.FrameLayout

/**
 * The keyboard view and its window's insets, in a window that is on screen (the debug typing
 * activity's): the service makes the view when the keyboard is first shown, in a window that
 * may have been laid out long before, and a view added then is given no insets unless it asks.
 * Without them the bar a hardware keyboard gets sat under the navigation bar's buttons.
 */
class KeyboardInsetsCase(private val instrumentation: Instrumentation) {
    private val listener = object : KeyboardView.Listener {
        override fun onAction(action: KeyboardView.Action) = Unit
        override fun onRow(row: Int) = Unit
        override fun onPage(next: Boolean) = Unit
    }

    fun run(case: (String, () -> Unit) -> Unit) {
        case("keyboard: a view added to a window that is already laid out takes the window's insets") {
            val intent = Intent(instrumentation.targetContext, TypingTestActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            val activity = instrumentation.startActivitySync(intent)
            try {
                instrumentation.waitForIdleSync()
                var view: KeyboardView? = null
                instrumentation.runOnMainSync {
                    val content = activity.findViewById<ViewGroup>(android.R.id.content)
                    check(content.isLaidOut) { "the activity's window is not laid out yet" }
                    view = KeyboardView(activity, listener).also {
                        content.addView(
                            it,
                            FrameLayout.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM,
                            ),
                        )
                    }
                }
                var window = 0
                var line = ""
                for (attempt in 1..40) {
                    instrumentation.waitForIdleSync()
                    instrumentation.runOnMainSync {
                        val v = view!!
                        line = v.describe().lineSequence().first()
                        window = if (v.isLaidOut) bottomOf(v.rootWindowInsets) else 0
                    }
                    if (window > 0 && "insetBottom=$window\t" in line) break
                    Thread.sleep(50)
                }
                if (window <= 0) throw AssertionError("the window has no inset at its bottom to tell by: $line")
                if ("insetBottom=$window\t" !in line) {
                    throw AssertionError("the window's bottom inset is $window px; the view has ${line.substringAfter("insetBottom=").substringBefore('\t')}")
                }
            } finally {
                activity.finish()
                instrumentation.waitForIdleSync()
            }
        }
    }

    /** The bottom inset the keyboard view keeps clear, as KeyboardView.onApplyWindowInsets reads it. */
    private fun bottomOf(insets: WindowInsets?): Int = when {
        insets == null -> 0
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.R -> insets.getInsets(
            WindowInsets.Type.navigationBars() or WindowInsets.Type.tappableElement() or WindowInsets.Type.displayCutout(),
        ).bottom
        else -> @Suppress("DEPRECATION") insets.systemWindowInsetBottom
    }
}
