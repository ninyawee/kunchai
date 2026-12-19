package org.saacoop.kunchai

import android.app.Instrumentation
import android.hardware.input.InputManager
import android.view.InputDevice
import android.view.inputmethod.InputMethodInfo
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.InputMethodSubtype

/**
 * Gives one hardware keyboard a layout for kunchai's subtype, as Settings > Physical keyboard
 * does, but any layout: Settings offers only those of the language the subtype hints at, so a
 * Thai layout cannot be chosen there. For ops/android-test.sh, on Android 14 and later, through
 * BridgeTest:
 *
 *     adb shell am instrument -w --no-hidden-api-checks \
 *         -e device "<the keyboard's name>" -e layout <a keyboard layout's descriptor> \
 *         org.saacoop.kunchai.debug.test/org.saacoop.kunchai.BridgeTest
 *
 * It calls InputManager.setKeyboardLayoutForInputDevice, which is not in the SDK (hence
 * --no-hidden-api-checks) and needs SET_KEYBOARD_LAYOUT, which adb's shell holds and lends to
 * an instrumentation. The answer is one line: `LAYOUT set ...` or `LAYOUT failed: why`.
 */
internal object SetKeyboardLayout {
    fun run(instrumentation: Instrumentation, name: String, layout: String): String =
        try {
            set(instrumentation, name, layout)
        } catch (e: Throwable) {
            "LAYOUT failed: ${e.cause ?: e}"
        }

    private fun set(instrumentation: Instrumentation, name: String, layout: String): String {
        val context = instrumentation.targetContext
        val device = InputDevice.getDeviceIds().asList().mapNotNull { InputDevice.getDevice(it) }
            .firstOrNull { it.name == name && !it.isVirtual }
            ?: return "LAYOUT failed: no keyboard named <$name>"
        val methods = context.getSystemService(InputMethodManager::class.java)
        val method = methods.inputMethodList.firstOrNull { it.packageName == context.packageName }
            ?: return "LAYOUT failed: ${context.packageName} has no input method"
        val subtype = method.getSubtypeAt(0)
        val input = context.getSystemService(InputManager::class.java)
        val identifier = InputDevice::class.java.getMethod("getIdentifier").invoke(device)
        // A UserHandle's hash code is the user's number.
        val user = android.os.Process.myUserHandle().hashCode()
        val automation = instrumentation.uiAutomation
        automation.adoptShellPermissionIdentity("android.permission.SET_KEYBOARD_LAYOUT")
        try {
            InputManager::class.java.getMethod(
                "setKeyboardLayoutForInputDevice",
                Class.forName("android.hardware.input.InputDeviceIdentifier"),
                Int::class.javaPrimitiveType,
                InputMethodInfo::class.java,
                InputMethodSubtype::class.java,
                String::class.java,
            ).invoke(input, identifier, user, method, subtype, layout)
        } finally {
            automation.dropShellPermissionIdentity()
        }
        return "LAYOUT set <$name> to $layout"
    }
}
