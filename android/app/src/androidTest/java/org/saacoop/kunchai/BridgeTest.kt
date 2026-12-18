package org.saacoop.kunchai

import android.app.Activity
import android.app.Instrumentation
import android.os.Bundle
import java.io.File

/**
 * The bridge end to end on a device, with the real lexicon the APK carries: Kotlin to JNI to
 * the Rust session and back; then the keyboard view's touch handling (KeyboardTouchCases) and
 * its window insets (KeyboardInsetsCase). A bare Instrumentation, so no test library is needed:
 *
 *     adb shell am instrument -w org.saacoop.kunchai.debug.test/org.saacoop.kunchai.BridgeTest
 *
 * prints one `PASS name` or `FAIL name: why` line per case, then `BRIDGE: n passed, m failed`.
 * Every case runs on this one thread, which owns every engine it opens. With `-e layout` it
 * runs no case and sets a hardware keyboard's layout instead (SetKeyboardLayout).
 */
class BridgeTest : Instrumentation() {
    private val lines = StringBuilder()
    private var failed = 0
    private var passed = 0

    private var arguments: Bundle? = null

    override fun onCreate(arguments: Bundle?) {
        super.onCreate(arguments)
        this.arguments = arguments
        start()
    }

    override fun onStart() {
        super.onStart()
        val result = Bundle()
        // Not a test run: ops/android-test.sh asks for a hardware keyboard's layout to be set.
        val layout = arguments?.getString("layout")
        if (layout != null) {
            val line = SetKeyboardLayout.run(this, arguments?.getString("device").orEmpty(), layout)
            result.putString(REPORT_KEY_STREAMRESULT, line + "\n")
            finish(if (line.startsWith("LAYOUT set")) Activity.RESULT_OK else Activity.RESULT_CANCELED, result)
            return
        }
        try {
            runAll()
        } catch (e: Throwable) {
            failed++
            lines.append("FAIL the run itself: ").append(e.stackTraceToString()).append('\n')
        }
        lines.append("BRIDGE: $passed passed, $failed failed\n")
        result.putString(REPORT_KEY_STREAMRESULT, lines.toString())
        finish(if (failed == 0) Activity.RESULT_OK else Activity.RESULT_CANCELED, result)
    }

    private fun case(name: String, body: () -> Unit) {
        try {
            body()
            passed++
            lines.append("PASS ").append(name).append('\n')
        } catch (e: Throwable) {
            failed++
            lines.append("FAIL ").append(name).append(": ").append(e.toString()).append('\n')
        }
    }

    private fun expect(condition: Boolean, why: () -> String) {
        if (!condition) throw AssertionError(why())
    }

    private fun <T> expectEqual(wanted: T, got: T, what: String) =
        expect(wanted == got) { "$what: wanted <$wanted>, got <$got>" }

    /** A fresh, empty directory under the app's cache. */
    private fun scratch(name: String): File {
        val dir = File(targetContext.cacheDir, "bridge-test/$name")
        dir.deleteRecursively()
        check(dir.mkdirs()) { "cannot make $dir" }
        return dir
    }

    private fun KunchaiSession.type(latin: String): SessionView {
        var view = view()
        for (c in latin) view = key(SessionKey.char(c.code))
        return view
    }

    private fun runAll() {
        val lexicon = Lexicon.install(targetContext)

        case("the lexicon is copied out of the APK with its licence and attribution") {
            expect(lexicon.isFile && lexicon.length() > 1_000_000) { "$lexicon: ${lexicon.length()} bytes" }
            for (name in listOf("LICENSE", "ATTRIBUTION.md", "lexicon.sha256")) {
                expect(File(lexicon.parentFile, name).isFile) { "no $name beside the lexicon" }
            }
            // A second install with nothing changed copies nothing.
            val before = lexicon.lastModified()
            Thread.sleep(1100)
            Lexicon.install(targetContext)
            expectEqual(before, lexicon.lastModified(), "the copy's time")
        }

        KunchaiEngine.open(lexicon, scratch("main")).use { engine ->
            case("the real lexicon loads") {
                expectEqual("", engine.lexiconError, "lexicon error")
                expect(engine.lexiconInfo.contains("lexicon.bin")) { "info: ${engine.lexiconInfo}" }
                expectEqual("", engine.memoryError, "memory error")
            }
            engine.newSession().use { session ->
                // Each case starts from a reset, so one failure does not spill into the next.
                case("kon gives คน first") {
                    session.reset()
                    val view = session.type("kon")
                    expect(view.composing && view.consumed) { "$view" }
                    expectEqual("kon", view.preedit, "preedit")
                    expectEqual("คน", view.rows.first().text, "first row")
                    expect(view.rows.any { it.isRaw && it.text == "kon" }) { "no raw row: ${view.rows}" }
                    expect(!view.choosing && !view.dead) { "$view" }
                }
                case("ma4 gives หมา first") {
                    session.reset()
                    val view = session.type("ma4")
                    expectEqual("ma4", view.preedit, "preedit")
                    expectEqual("หมา", view.rows.first().text, "first row")
                }
                case("sawasd then Space commits สวัสดี") {
                    session.reset()
                    session.type("sawasd")
                    val view = session.key(SessionKey.SPACE)
                    expectEqual("สวัสดี", view.commit, "commit")
                    expect(view.consumed && !view.composing && view.rows.isEmpty()) { "$view" }
                }
                case("select commits that row") {
                    session.reset()
                    val rows = session.type("kon").rows
                    val view = session.select(1)
                    expect(view.consumed) { "select committed nothing" }
                    expectEqual(rows[1].text, view.commit, "commit")
                    expect(!view.composing) { "$view" }
                    expect(!session.select(0).consumed) { "a select with nothing composed committed" }
                    expect(!session.select(-1).consumed) { "a negative row committed" }
                }
                case("Down moves the highlight and makes the session choosing") {
                    session.reset()
                    session.type("kon")
                    val view = session.key(SessionKey.DOWN)
                    expect(view.choosing && view.highlight == 1) { "$view" }
                }
                case("a character outside the BMP crosses JNI both ways") {
                    session.reset()
                    session.type("kon")
                    val view = session.key(SessionKey.char(0x1F600))
                    expectEqual("คน\uD83D\uDE00", view.commit, "commit")
                    expect(view.consumed && !view.composing) { "$view" }
                    val idle = session.key(SessionKey.char("😀".codePointAt(0)))
                    expect(!idle.consumed && idle.commit.isEmpty()) { "not composing: $idle" }
                }
                case("a control character is not typed") {
                    session.reset()
                    expectEqual(SessionKey.OTHER, SessionKey.char(0x07), "BEL")
                    expectEqual(SessionKey.OTHER, SessionKey.char(0x85), "NEL")
                    expectEqual(SessionKey.OTHER, SessionKey.char(0x110000), "past Unicode")
                }
            }
        }

        case("a pick is saved to memory.tsv and loaded by a new engine") {
            val data = scratch("memory")
            val memory = File(data, "kunchai/memory.tsv")
            var picked = ""
            KunchaiEngine.open(lexicon, data).use { engine ->
                engine.newSession().use { session ->
                    val rows = session.type("kon").rows
                    val row = rows.indexOfFirst { it.text != rows[0].text && !it.isRaw }
                    expect(row > 0) { "no second reading: $rows" }
                    picked = rows[row].text
                    expectEqual(picked, session.select(row).commit, "first pick")
                    // Both picks at the start of a text, as the new engine will be asked.
                    session.reset()
                    session.type("kon")
                    expectEqual(picked, session.select(session.view().rows.indexOfFirst { it.text == picked }).commit, "second pick")
                }
                expectEqual("", engine.saveMemory(), "save")
            }
            expect(memory.isFile) { "no $memory" }
            expect(memory.readText().contains(picked)) { "memory.tsv lacks $picked: ${memory.readText()}" }
            KunchaiEngine.open(lexicon, data).use { engine ->
                expectEqual("", engine.memoryError, "memory error")
                engine.newSession().use { session ->
                    expectEqual(picked, session.type("kon").rows.first().text, "first row after two picks")
                }
            }
        }

        case("a session with learning off teaches nothing") {
            val data = scratch("no-learning")
            KunchaiEngine.open(lexicon, data).use { engine ->
                engine.newSession().use { session ->
                    session.setLearning(false)
                    val rows = session.type("kon").rows
                    val row = rows.indexOfFirst { it.text != rows[0].text && !it.isRaw }
                    expect(session.select(row).consumed) { "the pick committed nothing" }
                }
                expectEqual("", engine.saveMemory(), "save")
            }
            expect(!File(data, "kunchai/memory.tsv").exists()) { "memory.tsv was written" }
        }

        case("Thai and an emoji in the lexicon's path cross JNI unharmed") {
            val dir = scratch("ทางไทย 😀")
            val copy = File(dir, "lexicon.bin")
            lexicon.copyTo(copy)
            KunchaiEngine.open(copy, dir).use { engine ->
                expectEqual("", engine.lexiconError, "lexicon error")
                expect(engine.lexiconInfo.contains("ทางไทย 😀")) { "info: ${engine.lexiconInfo}" }
            }
        }

        for ((name, make) in listOf<Pair<String, (File) -> File>>(
            "missing" to { dir -> File(dir, "nothing-here.bin") },
            "corrupt" to { dir -> File(dir, "lexicon.bin").also { it.writeBytes(ByteArray(4096) { i -> (i * 7).toByte() }) } },
        )) {
            case("a $name lexicon gives the plain error and only the raw Latin row") {
                val dir = scratch("lexicon-$name")
                KunchaiEngine.open(make(dir), dir).use { engine ->
                    expect(engine.lexiconError.isNotEmpty()) { "no error" }
                    expectEqual("", engine.lexiconInfo, "info")
                    engine.newSession().use { session ->
                        val view = session.type("kon")
                        expectEqual(listOf(SessionRow("kon", true)), view.rows, "rows")
                        expectEqual("kon", session.key(SessionKey.SPACE).commit, "Space")
                    }
                }
            }
        }

        case("a closed handle is an error, not a crash") {
            val engine = KunchaiEngine.open(lexicon, scratch("closed"))
            val session = engine.newSession()
            val other = engine.newSession()
            session.close()
            session.close()
            expectThrows("key on a closed session") { session.key(SessionKey.char('a'.code)) }
            expectThrows("reset on a closed session") { session.reset() }
            engine.close()
            engine.close()
            expect(other.isClosed) { "closing the engine left a session open" }
            expectThrows("key after the engine closed") { other.key(SessionKey.char('a'.code)) }
            expectThrows("new session on a closed engine") { engine.newSession() }
            expectThrows("save on a closed engine") { engine.saveMemory() }
        }

        case("a call from another thread is an error") {
            KunchaiEngine.open(lexicon, scratch("thread")).use { engine ->
                val session = engine.newSession()
                var caught: Throwable? = null
                val thread = Thread { caught = runCatching { session.key(SessionKey.char('k'.code)) }.exceptionOrNull() }
                thread.start()
                thread.join()
                expect(caught is KunchaiStateException) { "got $caught" }
                expectEqual("", session.view().preedit, "the other thread's key")
                expectEqual("k", session.key(SessionKey.char('k'.code)).preedit, "the owner's key")
            }
        }

        KeyboardTouchCases(targetContext).run(::case)
        KeyboardInsetsCase(this).run(::case)
    }

    private fun expectThrows(what: String, body: () -> Unit) {
        val thrown = runCatching(body).exceptionOrNull()
        expect(thrown is KunchaiStateException) { "$what: got $thrown" }
    }
}
