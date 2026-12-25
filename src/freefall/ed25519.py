"""Ed25519 signature check in plain Python (RFC 8032, section 5.1.7).

Why it exists: the update check (update.py) is the only thing Freefall asks of
the `cryptography` package, and since version 49 that package has no ready-made
build for Intel Macs. The Intel Mac app ships without it and checks the
signature here. Every other build still uses `cryptography`.

Verify only. Everything it touches is public (a public key, a signature, a
published file), so how long it takes tells nobody anything. Do not add signing
or key generation: Python integers do not run in constant time, so they would
leak a private key.

Strict where RFC 8032 allows a choice: only the one canonical encoding of a key
is read, and s must be below the group order, so a signature has exactly one
valid form.
"""

from __future__ import annotations

import hashlib

KEY_BYTES = 32
SIGNATURE_BYTES = 64

P = 2**255 - 19  # the field
L = 2**252 + 27742317777372353535851937790883648493  # the order of the base point
D = -121665 * pow(121666, -1, P) % P  # the curve: -x^2 + y^2 = 1 + D x^2 y^2
SQRT_M1 = pow(2, (P - 1) // 4, P)

# A point (x, y) kept as (X, Y, Z, T): x = X/Z, y = Y/Z, xy = T/Z.
Point = tuple[int, int, int, int]
NEUTRAL: Point = (0, 1, 1, 0)


def _add(p: Point, q: Point) -> Point:
    """p + q (RFC 8032, 5.1.4). Complete: it doubles too, and has no special cases."""
    a = (p[1] - p[0]) * (q[1] - q[0]) % P
    b = (p[1] + p[0]) * (q[1] + q[0]) % P
    c = 2 * p[3] * q[3] * D % P
    d = 2 * p[2] * q[2] % P
    e, f, g, h = b - a, d - c, d + c, b + a
    return e * f % P, g * h % P, f * g % P, e * h % P


def _multiply(n: int, p: Point) -> Point:
    total = NEUTRAL
    while n:
        if n & 1:
            total = _add(total, p)
        p = _add(p, p)
        n >>= 1
    return total


def _decode(raw: bytes) -> Point | None:
    """The point these 32 bytes stand for (RFC 8032, 5.1.3), or None when they
    are not the canonical encoding of a point on the curve."""
    y = int.from_bytes(raw, "little")
    x_is_odd = y >> 255
    y &= (1 << 255) - 1
    if y >= P:
        return None
    u, v = (y * y - 1) % P, (D * y * y + 1) % P
    x = u * pow(v, 3, P) * pow(u * pow(v, 7, P), (P - 5) // 8, P) % P  # a square root of u/v, if there is one
    if (v * x * x - u) % P:
        x = x * SQRT_M1 % P
        if (v * x * x - u) % P:
            return None
    if x == 0 and x_is_odd:
        return None
    if x & 1 != x_is_odd:
        x = P - x
    return x, y, 1, x * y % P


def _encode(p: Point) -> bytes:
    scale = pow(p[2], -1, P)
    x, y = p[0] * scale % P, p[1] * scale % P
    return (y | (x & 1) << 255).to_bytes(KEY_BYTES, "little")


BASE = _decode((4 * pow(5, -1, P) % P).to_bytes(KEY_BYTES, "little"))  # y = 4/5, x even
assert BASE is not None  # noqa: S101 (a constant; also tells the type checker)


def verify(public_key: bytes, signature: bytes, message: bytes) -> bool:
    """Whether `signature` is `public_key`'s signature of `message`."""
    if len(public_key) != KEY_BYTES or len(signature) != SIGNATURE_BYTES:
        return False
    key = _decode(public_key)
    r, s = signature[:32], int.from_bytes(signature[32:], "little")
    if key is None or s >= L:
        return False
    k = int.from_bytes(hashlib.sha512(r + public_key + message).digest(), "little") % L
    minus_key = (P - key[0], key[1], key[2], P - key[3])
    # s*B = R + k*A, checked as R = s*B - k*A. Comparing bytes also refuses an
    # R that is written in a non-canonical way.
    return _encode(_add(_multiply(s, BASE), _multiply(k, minus_key))) == r
