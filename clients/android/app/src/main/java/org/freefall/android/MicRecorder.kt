package org.freefall.android

import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Process
import kotlin.concurrent.thread

/**
 * Push-to-talk: PCM16 mono at the 24 kHz the brain accepts, streamed as
 * kind-2 binary frames while the button is held; `input.audio.end` on
 * release ends the utterance and the brain runs its configured STT (set
 * `stt_language = "hi"` for Hindi — the transcript, not the UI, follows it).
 *
 * Devices without a 24 kHz source record at 48 kHz and average each pair of
 * samples down to 24 kHz.
 */
class MicRecorder(private val onChunk: (ByteArray) -> Unit) {

    @Volatile
    var recording = false
        private set

    private var recordThread: Thread? = null
    private var record: AudioRecord? = null

    fun start(): String? {
        if (recording) return null
        val minBuffer = AudioRecord.getMinBufferSize(
            Protocol.AUDIO_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        val direct = minBuffer > 0
        val rate = if (direct) Protocol.AUDIO_RATE else 48000
        val bufferSize = maxOf(if (direct) minBuffer else 0, 8192) * 2
        val rec = try {
            AudioRecord(
                MediaRecorder.AudioSource.VOICE_RECOGNITION,
                rate,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                bufferSize,
            )
        } catch (_: Exception) {
            return "microphone unavailable"
        }
        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            rec.release()
            return "microphone unavailable"
        }
        record = rec
        recording = true
        recordThread = thread(name = "freefall-mic") {
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            rec.startRecording()
            val buf = ByteArray(4096)
            val downsampled = if (rate != Protocol.AUDIO_RATE) ByteArray(2048) else null
            while (recording) {
                val n = rec.read(buf, 0, buf.size)
                if (n > 0) {
                    if (downsampled == null) {
                        onChunk(buf.copyOf(n))
                    } else {
                        // 48k -> 24k: average each adjacent pair (little-endian).
                        var o = 0
                        var i = 0
                        while (i + 3 < n) {
                            val a = ((buf[i].toInt() and 0xff) or (buf[i + 1].toInt() shl 8)).toShort()
                            val b = ((buf[i + 2].toInt() and 0xff) or (buf[i + 3].toInt() shl 8)).toShort()
                            val avg = ((a.toInt() + b.toInt()) / 2).toShort()
                            downsampled[o] = (avg.toInt() and 0xff).toByte()
                            downsampled[o + 1] = ((avg.toInt() shr 8) and 0xff).toByte()
                            o += 2
                            i += 4
                        }
                        if (o > 0) onChunk(downsampled.copyOf(o))
                    }
                }
            }
            runCatching { rec.stop() }
            rec.release()
        }
        return null
    }

    /** Stop recording; returns true when a utterance was captured. */
    fun stop(): Boolean {
        if (!recording) return false
        recording = false
        recordThread?.join(500)
        recordThread = null
        record = null
        return true
    }
}
