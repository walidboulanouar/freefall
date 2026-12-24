import asyncio

from freefall.audio import FakeSTT, VoicePipeline

RATE = 16_000
SPEECH = b"\x40\x1f" * 1440
SILENCE = bytes(RATE)


def test_early_intent_callback_failure_does_not_stop_the_utterance():
    async def run():
        received = []

        async def intents(_text):
            raise RuntimeError("intent callback failed")

        async def finals(text):
            received.append(text)

        async def chunks():
            yield SPEECH, RATE
            yield SPEECH, RATE
            await asyncio.sleep(0)
            yield SILENCE, RATE

        pipe = VoicePipeline(
            FakeSTT("scroll"),
            None,
            partial_every_s=0,
            min_words_for_intent=1,
            on_intent=intents,
            on_final=finals,
        )
        events = await asyncio.wait_for(pipe.run(chunks()), 2)
        assert [e.kind for e in events if e.kind != "partial"] == ["intent", "final"]
        assert received == ["scroll"]

    asyncio.run(run())


def test_cancelled_run_cancels_a_pending_intent_callback():
    async def run():
        entered = asyncio.Event()
        cancelled = asyncio.Event()

        async def intents(_text):
            entered.set()
            try:
                await asyncio.Event().wait()
            except asyncio.CancelledError:
                cancelled.set()
                raise

        async def chunks():
            yield SPEECH, RATE
            yield SPEECH, RATE
            await entered.wait()
            yield SILENCE, RATE

        pipe = VoicePipeline(
            FakeSTT("scroll"),
            None,
            partial_every_s=0,
            min_words_for_intent=1,
            on_intent=intents,
        )
        task = asyncio.create_task(pipe.run(chunks()))
        await asyncio.wait_for(entered.wait(), 2)
        await asyncio.sleep(0)
        task.cancel()
        try:
            await asyncio.wait_for(task, 2)
        except asyncio.CancelledError:
            pass
        else:
            raise AssertionError("run cancellation was swallowed")
        assert cancelled.is_set()

    asyncio.run(run())


class SpeakingStream:
    def __init__(self, rate):
        self.rate = rate
        self.parts = []
        self.closed = False

    async def feed(self, pcm, *, final=False):
        if pcm:
            self.parts.append(pcm)
        return "open my notes app"

    async def close(self):
        self.closed = True


class SpeakingSTT:
    name = "gigaam:v4-stream"

    def __init__(self):
        self.streams = []

    def create_stream(self, rate):
        stream = SpeakingStream(rate)
        self.streams.append(stream)
        return stream

    async def transcribe(self, pcm, rate):
        raise AssertionError("stream mode must use incremental decode")


def test_stream_intent_callback_failure_does_not_stop_the_utterance():
    async def run():
        entered = asyncio.Event()
        finals = []

        async def intents(_text):
            entered.set()
            raise RuntimeError("intent callback failed")

        async def on_final(text):
            finals.append(text)

        stt = SpeakingSTT()
        pipe = VoicePipeline(
            stt,
            None,
            partial_every_s=0,
            min_words_for_intent=1,
            on_intent=intents,
            on_final=on_final,
        )
        speech = b"\x10\x20" * (16000 * 150 // 1000)
        silence = bytes(16000 * 600 // 1000 * 2)
        cut = 16000 * 60 // 1000 * 2

        async def chunks():
            yield speech[:cut], 16000
            yield speech[cut:], 16000
            await entered.wait()
            yield silence, 16000

        events = await asyncio.wait_for(pipe.run(chunks()), 2)
        assert [e.kind for e in events if e.kind != "partial"] == ["intent", "final"]
        assert finals == ["open my notes app"]
        assert stt.streams[0].closed

    asyncio.run(run())


def test_stream_cancelled_run_cancels_pending_callback_and_closes_stream():
    async def run():
        entered = asyncio.Event()
        cancelled = asyncio.Event()

        async def intents(_text):
            entered.set()
            try:
                await asyncio.Event().wait()
            except asyncio.CancelledError:
                cancelled.set()
                raise

        stt = SpeakingSTT()
        pipe = VoicePipeline(stt, None, partial_every_s=0, min_words_for_intent=1, on_intent=intents)
        speech = b"\x10\x20" * (16000 * 150 // 1000)
        silence = bytes(16000 * 600 // 1000 * 2)
        cut = 16000 * 60 // 1000 * 2

        async def chunks():
            yield speech[:cut], 16000
            yield speech[cut:], 16000
            await entered.wait()
            yield silence, 16000

        task = asyncio.create_task(pipe.run(chunks()))
        await asyncio.wait_for(entered.wait(), 2)
        await asyncio.sleep(0)
        task.cancel()
        try:
            await asyncio.wait_for(task, 2)
        except asyncio.CancelledError:
            pass
        else:
            raise AssertionError("run cancellation was swallowed")
        assert cancelled.is_set()
        assert stt.streams[0].closed

    asyncio.run(run())
