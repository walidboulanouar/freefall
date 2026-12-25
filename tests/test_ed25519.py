"""The signature check an Intel Mac uses in place of `cryptography` (src/freefall/ed25519.py).

RFC 8032's own examples, every way a signature or key can be wrong that the RFC
names, and, where the package is installed, the same answers as `cryptography`."""

from __future__ import annotations

import random
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))

from fake_github import public_key, sign_raw  # noqa: E402
from freefall import ed25519  # noqa: E402

# RFC 8032, 7.1: secret key, public key, message, signature.
RFC_8032 = [
    (
        "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
        "",
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46b"
        "d25bf5f0595bbe24655141438e7a100b",
    ),
    (
        "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
        "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
        "72",
        "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c"
        "387b2eaeb4302aeeb00d291612bb0c00",
    ),
    (
        "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7",
        "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
        "af82",
        "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc659"
        "4a7c15e9716ed28dc027beceea1ec40a",
    ),
]
KEY, SIGNATURE = bytes.fromhex(RFC_8032[2][1]), bytes.fromhex(RFC_8032[2][3])
MESSAGE = bytes.fromhex(RFC_8032[2][2])


def le(n: int) -> bytes:
    return n.to_bytes(32, "little")


@pytest.mark.parametrize("secret, key, message, signature", [[bytes.fromhex(x) for x in v] for v in RFC_8032])
def test_the_rfcs_examples(secret, key, message, signature):
    assert ed25519.verify(key, signature, message)
    assert not ed25519.verify(key, signature, message + b"x")
    # The signer the update tests use is right too, so what they prove holds.
    assert public_key(secret) == key and sign_raw(secret, message) == signature


@pytest.mark.parametrize("at", range(64))
def test_one_wrong_bit_anywhere_in_the_signature_is_refused(at):
    wrong = bytearray(SIGNATURE)
    wrong[at] ^= 1 << (at % 8)
    assert not ed25519.verify(KEY, bytes(wrong), MESSAGE)


def test_a_signature_has_one_form_only():
    """s + L passes the same equation, so it must be refused by its size."""
    s = int.from_bytes(SIGNATURE[32:], "little")
    assert not ed25519.verify(KEY, SIGNATURE[:32] + le(s + ed25519.L), MESSAGE)


@pytest.mark.parametrize(
    "key",
    [
        le(2),  # not on the curve
        le(ed25519.P + 1),  # y = 1 written as p + 1
        le(1 | 1 << 255),  # x = 0 with the sign bit set
        KEY[:31],
        KEY + b"\0",
        b"",
    ],
)
def test_a_key_that_is_not_a_canonical_point_is_refused(key):
    # s = 0 with R = the neutral point is what a forger would try with a weak key.
    assert not ed25519.verify(key, le(1) + le(0), MESSAGE)
    assert not ed25519.verify(key, SIGNATURE, MESSAGE)


@pytest.mark.parametrize("signature", [b"", SIGNATURE[:63], SIGNATURE + b"\0"])
def test_a_signature_of_the_wrong_length_is_refused(signature):
    assert not ed25519.verify(KEY, signature, MESSAGE)


def test_the_same_answers_as_cryptography():
    exceptions = pytest.importorskip("cryptography.exceptions")
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

    def package(key: bytes, signature: bytes, message: bytes) -> bool:
        try:
            Ed25519PublicKey.from_public_bytes(key).verify(signature, message)
        except exceptions.InvalidSignature:
            return False
        return True

    rnd = random.Random(8032)
    for size in (0, 1, 32, 1000):
        secret, message = rnd.randbytes(32), rnd.randbytes(size)
        key, signature = public_key(secret), sign_raw(secret, message)
        assert ed25519.verify(key, signature, message) and package(key, signature, message)
        for _ in range(8):
            wrong = bytearray(key + signature)
            wrong[rnd.randrange(96)] ^= 1 << rnd.randrange(8)
            args = bytes(wrong[:32]), bytes(wrong[32:]), message
            assert ed25519.verify(*args) == package(*args)
