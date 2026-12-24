"""Local talking voices stay on this Mac."""

from freefall.audio import tts


def test_english_voices_include_a_default():
    names = tts.english_voices()
    assert names
    assert tts.default_voice() in names


def test_speak_pcm_returns_audio():
    pcm = tts.speak_pcm("Done.")
    assert len(pcm) > 1000
    assert len(pcm) % 2 == 0


def test_urdu_text_uses_the_local_piper_voice():
    if not tts.urdu_available():
        return
    pcm = tts.speak_pcm("میں یہاں ہوں۔")
    assert len(pcm) > 1000
    assert len(pcm) % 2 == 0


def test_urdu_mode_follows_language_or_script():
    assert tts.wants_urdu("ur")
    assert tts.wants_urdu("", "سفاری کھولو")
    assert not tts.wants_urdu("en", "open Safari")
