package org.saacoop.kunchai

import android.content.Context
import java.io.File
import java.io.IOException

/**
 * The lexicon the APK carries as assets/lexicon/ (built by kunchai-lexgen during the Gradle
 * build; CC BY-SA 4.0, a separate work from the code), copied to the no-backup files directory
 * so the engine can read it from a path. LICENSE and ATTRIBUTION.md travel with it.
 */
object Lexicon {
    private const val ASSET_DIR = "lexicon"
    private const val LEXICON = "lexicon.bin"
    private const val STAMP = "lexicon.sha256"

    /** Copied with the lexicon, in this order; the stamp is written last. */
    private val FILES = listOf(LEXICON, "LICENSE", "ATTRIBUTION.md")

    private val lock = Any()

    /** Where the copy lives, whether or not it is there. */
    fun file(context: Context): File = File(File(context.noBackupFilesDir, ASSET_DIR), LEXICON)

    /**
     * The lexicon file to open, copied from the APK when it is missing or the APK's lexicon
     * changed (its SHA-256, written beside it at build time, differs from the copy's). Throws
     * [IOException] when the copy fails; the engine then reports the missing file itself.
     */
    @Throws(IOException::class)
    fun install(context: Context): File = synchronized(lock) {
        val lexicon = file(context)
        val dir = lexicon.parentFile!!
        val stamp = File(dir, STAMP)
        val assets = context.assets
        val wanted = assets.open("$ASSET_DIR/$STAMP").use { it.readBytes() }
        if (lexicon.isFile && stamp.isFile && stamp.readBytes().contentEquals(wanted)) {
            return lexicon
        }
        if (!dir.isDirectory && !dir.mkdirs()) throw IOException("cannot make $dir")
        stamp.delete()
        for (name in FILES) {
            assets.open("$ASSET_DIR/$name").use { input -> replace(File(dir, name)) { input.copyTo(it) } }
        }
        replace(stamp) { it.write(wanted) }
        lexicon
    }

    /** The attribution the lexicon's licence asks for, as the APK carries it. */
    fun attribution(context: Context): String =
        context.assets.open("$ASSET_DIR/ATTRIBUTION.md").use { String(it.readBytes(), Charsets.UTF_8) }

    /** The lexicon's licence (CC BY-SA 4.0), as the APK carries it. */
    fun licence(context: Context): String =
        context.assets.open("$ASSET_DIR/LICENSE").use { String(it.readBytes(), Charsets.UTF_8) }

    /** Writes [target] through a temporary file beside it, then renames it into place. */
    private fun replace(target: File, write: (java.io.OutputStream) -> Unit) {
        val temporary = File(target.parentFile, "${target.name}.tmp")
        temporary.outputStream().use { out ->
            write(out)
            out.fd.sync()
        }
        if (!temporary.renameTo(target)) {
            temporary.delete()
            throw IOException("cannot rename $temporary to $target")
        }
    }
}
