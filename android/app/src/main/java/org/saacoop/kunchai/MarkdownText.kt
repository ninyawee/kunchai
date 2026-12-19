// Just enough Markdown for data/ATTRIBUTION.md: headings, paragraphs, bullet lists, block
// quotes, bold, italics, code and links. Links open in the browser; the app itself has no internet access.
package org.saacoop.kunchai

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp

/** A block of the document. */
private sealed interface Block {
    data class Heading(val level: Int, val text: String) : Block
    data class Paragraph(val text: String) : Block
    data class Bullet(val text: String) : Block
    data class Quote(val text: String) : Block
}

private fun blocks(markdown: String): List<Block> {
    val out = ArrayList<Block>()
    var paragraph = StringBuilder()
    var bullet: StringBuilder? = null
    var quote = StringBuilder()
    fun flushQuote() {
        if (quote.isNotEmpty()) out.add(Block.Quote(quote.toString()))
        quote = StringBuilder()
    }
    fun flush() {
        flushQuote()
        bullet?.let { out.add(Block.Bullet(it.toString())) }
        bullet = null
        if (paragraph.isNotEmpty()) out.add(Block.Paragraph(paragraph.toString()))
        paragraph = StringBuilder()
    }
    for (raw in markdown.lines()) {
        val line = raw.trimEnd()
        when {
            line.isBlank() -> flush()
            line.startsWith(">") -> {
                bullet?.let { out.add(Block.Bullet(it.toString())) }
                bullet = null
                if (paragraph.isNotEmpty()) out.add(Block.Paragraph(paragraph.toString()))
                paragraph = StringBuilder()
                val inner = line.drop(1).trim()
                if (inner.isEmpty()) {
                    flushQuote()
                } else {
                    if (quote.isNotEmpty()) quote.append(' ')
                    quote.append(inner)
                }
            }
            line.startsWith("#") -> {
                flush()
                val level = line.takeWhile { it == '#' }.length
                out.add(Block.Heading(level, line.drop(level).trim()))
            }
            line.startsWith("- ") -> {
                flush()
                bullet = StringBuilder(line.drop(2).trim())
            }
            bullet != null && raw.startsWith("  ") -> bullet!!.append(' ').append(line.trim())
            else -> {
                bullet?.let { out.add(Block.Bullet(it.toString())) }
                bullet = null
                if (paragraph.isNotEmpty()) paragraph.append(' ')
                paragraph.append(line.trim())
            }
        }
    }
    flush()
    return out
}

/** Inline Markdown: **bold**, *italic*, `code`, [text](url) and <url>. */
private fun inline(text: String, link: Color): AnnotatedString = buildAnnotatedString {
    var i = 0
    val linkStyle = TextLinkStyles(SpanStyle(color = link, textDecoration = TextDecoration.Underline))
    while (i < text.length) {
        val rest = text.substring(i)
        val bold = Regex("^\\*\\*(.+?)\\*\\*").find(rest)
        val italic = Regex("^\\*(.+?)\\*").find(rest)
        val code = Regex("^`(.+?)`").find(rest)
        val named = Regex("^\\[(.+?)]\\((\\S+?)\\)").find(rest)
        val auto = Regex("^<(https?://[^>]+)>").find(rest)
        when {
            bold != null -> {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(bold.groupValues[1]) }
                i += bold.value.length
            }
            italic != null -> {
                withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(italic.groupValues[1]) }
                i += italic.value.length
            }
            code != null -> {
                withStyle(SpanStyle(fontFamily = FontFamily.Monospace)) { append(code.groupValues[1]) }
                i += code.value.length
            }
            named != null -> {
                withLink(LinkAnnotation.Url(named.groupValues[2], linkStyle)) { append(named.groupValues[1]) }
                i += named.value.length
            }
            auto != null -> {
                withLink(LinkAnnotation.Url(auto.groupValues[1], linkStyle)) { append(auto.groupValues[1]) }
                i += auto.value.length
            }
            else -> {
                append(text[i])
                i++
            }
        }
    }
}

@Composable
fun MarkdownText(markdown: String) {
    val link = MaterialTheme.colorScheme.primary
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (b in blocks(markdown)) {
            when (b) {
                is Block.Heading -> Text(
                    inline(b.text, link),
                    style = if (b.level <= 1) MaterialTheme.typography.titleMedium else MaterialTheme.typography.titleSmall,
                )
                is Block.Paragraph -> Text(inline(b.text, link), style = MaterialTheme.typography.bodySmall)
                is Block.Quote -> Row(Modifier.height(IntrinsicSize.Min)) {
                    Box(Modifier.width(3.dp).fillMaxHeight().background(MaterialTheme.colorScheme.outlineVariant))
                    Text(
                        inline(b.text, link),
                        modifier = Modifier.padding(start = 10.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                is Block.Bullet -> Row {
                    Text("•  ", style = MaterialTheme.typography.bodySmall)
                    Text(inline(b.text, link), style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}
