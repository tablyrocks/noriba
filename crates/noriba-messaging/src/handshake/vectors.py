#!/usr/bin/env python3
"""Independent expected values for handshake/vectors.rs (#357, spec section 5.2).

Standard library only. Run: py -3 vectors.py
It builds the key schedule (HKDF-SHA512 per RFC 5869), the transcript layout, the tags and the ticket proofs
from the spec text, never from the Rust code under test.
"""
import hashlib
import hmac


def hkdf_extract(salt, ikm):
    if not salt:
        salt = b"\x00" * 64  # RFC 5869: no salt = HashLen zero bytes
    return hmac.new(salt, ikm, hashlib.sha512).digest()


def hkdf_expand(prk, info, length):
    out, t, i = b"", b"", 1
    while len(out) < length:
        t = hmac.new(prk, t + info + bytes([i]), hashlib.sha512).digest()
        out += t
        i += 1
    return out[:length]


def lv(b):
    # unsigned LEB128 length prefix, then the bytes
    n, p = len(b), b""
    while True:
        low = n & 0x7F
        n >>= 7
        if n == 0:
            p += bytes([low])
            break
        p += bytes([low | 0x80])
    return p + b


def hm(key, data):
    return hmac.new(key, data, hashlib.sha512).digest()


def endpoint(a, port):
    return bytes(a) + port.to_bytes(2, "big")


isk = bytes(range(64))
prk = hkdf_extract(b"", isk)
kc_i = hkdf_expand(prk, b"noriba-cpace/v1 kc-i", 64)
kc_r = hkdf_expand(prk, b"noriba-cpace/v1 kc-r", 64)
i2r = hkdf_expand(prk, b"noriba-cpace/v1 i2r", 32)
r2i = hkdf_expand(prk, b"noriba-cpace/v1 r2i", 32)
ticket_id = hkdf_expand(prk, b"noriba-cpace/v1 ticket-id", 16)
ticket_secret = hkdf_expand(prk, b"noriba-cpace/v1 ticket", 32)

ci = b"noriba-cpace-lan/v1"
sid = bytes(range(0x10, 0x20))
ad_a = bytes([2]) + bytes(range(0x20, 0x30))  # kind Mirror || instance
ad_b = bytes([2]) + bytes(range(0x30, 0x40))
ya = bytes(range(0x40, 0x60))
yb = bytes(range(0x60, 0x80))
ini = endpoint((192, 168, 1, 10), 50000)
res = endpoint((192, 168, 1, 20), 47321)
counter = 0x0102030405060708

offer_proof = hm(ticket_secret, b"noriba-ticket/v1 offer" + lv(ci) + counter.to_bytes(8, "big") + sid + ad_a + ya)[:32]
offer_ext = ticket_id + counter.to_bytes(8, "big") + offer_proof
ack_proof = hm(ticket_secret, b"noriba-ticket/v1 ack" + lv(ci) + lv(offer_ext) + sid + ad_a + ya + ad_b + yb)[:32]


def transcript(offer, mtype, oext, ack):
    return (bytes([offer, mtype]) + lv(ini) + lv(res) + lv(ya) + lv(ad_a) + lv(yb) + lv(ad_b) + lv(oext) + lv(ack))


t1 = transcript(0, 1, b"", b"")
t2 = transcript(1, 2, offer_ext, ack_proof)
vals = {
    "ISK": isk, "KC_I": kc_i, "KC_R": kc_r, "I2R": i2r, "R2I": r2i, "TICKET_ID": ticket_id,
    "TICKET_SECRET": ticket_secret, "OFFER_PROOF": offer_proof, "OFFER_EXT": offer_ext, "ACK_PROOF": ack_proof,
    "TRANSCRIPT_1": t1, "TB_1": hm(kc_r, b"R" + t1)[:32], "TA_1": hm(kc_i, b"I" + t1)[:32],
    "TRANSCRIPT_2": t2, "TB_2": hm(kc_r, b"R" + t2)[:32], "TA_2": hm(kc_i, b"I" + t2)[:32],
}
for k, v in vals.items():
    print(f"{k} = {v.hex()}")
