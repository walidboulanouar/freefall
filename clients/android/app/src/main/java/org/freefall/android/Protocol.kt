package org.freefall.android

import org.json.JSONObject
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.random.Random

/**
 * The Freefall v1 wire format (protocol/freefall-protocol.v1.json):
 *
 * - JSON text frames: an envelope `{type, id?, session?, ts?, data}` where
 *   only `type` and `data` are required from the client.
 * - Binary media frames: 13-byte big-endian header `>BdI` = kind u8,
 *   ts f64 (client clock, seconds since session.create), seq u32, then the
 *   payload. kind 1 = JPEG picture, kind 2 = PCM16 24 kHz mono little-endian.
 *   After every JPEG the client sends `media.frame.meta` with the same seq.
 *
 * One clock: `ts`, `captured` and CommandResult.`at` are all
 * [SessionClock.seconds], so the brain's `client_to_session` offset works.
 */
object Protocol {
    const val URL_PATH = "/v1/session"
    const val CLIENT_NAME = "Freefall.android/0.1"

    const val KIND_JPEG = 1
    const val KIND_AUDIO = 2

    const val HEADER_BYTES = 13

    /** Audio format the brain accepts: PCM16, 24 kHz, mono. */
    const val AUDIO_RATE = 24000

    fun envelope(type: String, data: JSONObject, session: String?, ts: Double?, id: String? = null): String {
        val e = JSONObject()
        e.put("type", type)
        e.put("data", data)
        if (id != null) e.put("id", id)
        if (session != null) e.put("session", session)
        if (ts != null) e.put("ts", ts)
        return e.toString()
    }

    /** kind + ts + seq header, then payload. */
    fun mediaFrame(kind: Int, ts: Double, seq: Int, payload: ByteArray): ByteArray {
        val buf = ByteBuffer.allocate(HEADER_BYTES + payload.size).order(ByteOrder.BIG_ENDIAN)
        buf.put(kind.toByte())
        buf.putDouble(ts)
        buf.putInt(seq)
        buf.put(payload)
        return buf.array()
    }

    fun newEventId(): String = "evt_" + Random.nextLong().toULong().toString(16).padStart(16, '0')
}

/** Seconds since session.create on one monotonic clock. */
class SessionClock {
    private var startMs = android.os.SystemClock.elapsedRealtime()

    fun restart() {
        startMs = android.os.SystemClock.elapsedRealtime()
    }

    fun seconds(): Double = (android.os.SystemClock.elapsedRealtime() - startMs) / 1000.0
}
