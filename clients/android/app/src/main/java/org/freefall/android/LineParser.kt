package org.freefall.android

/**
 * The command-line tokenizer shared by the executor and the draw overlay:
 * whitespace-separated words, double-quoted strings with `\n`, `\t`, `\"`
 * and `\\` escapes. Returns null on an unterminated quote.
 */
fun tokenizeLine(line: String): List<String>? {
    val out = ArrayList<String>()
    var i = 0
    while (i < line.length) {
        when {
            line[i].isWhitespace() -> i++
            line[i] == '"' -> {
                val sb = StringBuilder()
                i++
                var closed = false
                while (i < line.length) {
                    val c = line[i]
                    when {
                        c == '\\' && i + 1 < line.length -> {
                            val n = line[i + 1]
                            sb.append(
                                when (n) {
                                    'n' -> '\n'
                                    't' -> '\t'
                                    else -> n
                                },
                            )
                            i += 2
                        }
                        c == '"' -> {
                            closed = true
                            i++
                            break
                        }
                        else -> {
                            sb.append(c)
                            i++
                        }
                    }
                }
                if (!closed) return null
                out += sb.toString()
            }
            else -> {
                val start = i
                while (i < line.length && !line[i].isWhitespace()) i++
                out += line.substring(start, i)
            }
        }
    }
    return out
}
