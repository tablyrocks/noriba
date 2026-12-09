//! Long-lived stream framing for the mirror connection.
//!
//! The same framing serves message sessions and mirror sessions (`handshake::Session`), so its error
//! texts name no path.
//!
//! Each direction has its own key (derived from the handshake's session key) and an
//! implicit counter nonce, so a replayed, reordered or reflected frame fails to decrypt.
//! Wire format: `[4B ciphertext length (BE)][ciphertext]`; the nonce is never sent.

use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, KeyInit},
};
use hkdf::Hkdf;
use sha2::Sha256;
use std::io::{self, Read, Write};

/// Length of the Poly1305 tag every ciphertext ends with; a shorter frame cannot be valid.
pub const TAG_LEN: usize = 16;

/// Largest ciphertext (plaintext plus the 16-byte tag) one message-path frame may carry.
pub const MAX_MESSAGE_FRAME: usize = 256 * 1024;

/// Largest ciphertext (plaintext plus the 16-byte tag) one frame may carry.
pub const MAX_MIRROR_FRAME: usize = 4 * 1024 * 1024;

const INFO_C2S: &[u8] = b"noriba-mirror-c2s";
const INFO_S2C: &[u8] = b"noriba-mirror-s2c";

/// Per-direction keys: `c2s` protects client-to-server frames, `s2c` the reverse.
pub struct DirectionKeys {
    pub c2s: [u8; 32],
    pub s2c: [u8; 32],
}

/// Derives both direction keys from the handshake's session key (HKDF-SHA256, no salt).
pub fn derive_direction_keys(session_key: &[u8; 32]) -> DirectionKeys {
    let hk = Hkdf::<Sha256>::new(None, session_key);
    let mut c2s = [0u8; 32];
    let mut s2c = [0u8; 32];
    // A 32-byte output is far below the HKDF-SHA256 limit, so expand cannot fail.
    hk.expand(INFO_C2S, &mut c2s)
        .expect("32 bytes is a valid HKDF output length");
    hk.expand(INFO_S2C, &mut s2c)
        .expect("32 bytes is a valid HKDF output length");
    DirectionKeys { c2s, s2c }
}

fn nonce_for(counter: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_be_bytes());
    n
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn poisoned() -> io::Error {
    invalid("frame stream is poisoned")
}

/// Writes encrypted frames with an incrementing counter nonce.
pub struct FrameWriter {
    cipher: ChaCha20Poly1305,
    counter: u64,
    poisoned: bool,
}

impl FrameWriter {
    pub fn new(key: &[u8; 32]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new(key.into()),
            counter: 0,
            poisoned: false,
        }
    }

    #[cfg(test)]
    fn counter(&self) -> u64 {
        self.counter
    }

    /// Encrypts `plaintext` and writes one frame, then flushes.
    ///
    /// The nonce counter is spent right after encryption, before any I/O, so a nonce is
    /// never reused. Any `Err` other than an oversized plaintext leaves the stream unusable
    /// (bytes may be half-written): the writer is poisoned, later calls fail without
    /// touching `w`, and the connection must be dropped.
    pub fn write<W: Write>(&mut self, w: &mut W, plaintext: &[u8]) -> io::Result<()> {
        if self.poisoned {
            return Err(poisoned());
        }
        // Checked before encrypting so a refused frame spends no nonce and writes nothing.
        if plaintext.len().saturating_add(TAG_LEN) > MAX_MIRROR_FRAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "frame exceeds the maximum size",
            ));
        }
        let result = self.write_inner(w, plaintext);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }

    fn write_inner<W: Write>(&mut self, w: &mut W, plaintext: &[u8]) -> io::Result<()> {
        let n = self.counter;
        let nonce_bytes = nonce_for(n);
        let ciphertext = self
            .cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
            .map_err(|_| io::Error::other("frame encryption failed"))?;
        self.counter = n
            .checked_add(1)
            .ok_or_else(|| io::Error::other("frame counter exhausted"))?;
        w.write_all(&(ciphertext.len() as u32).to_be_bytes())?;
        w.write_all(&ciphertext)?;
        w.flush()?;
        Ok(())
    }
}

/// Reads encrypted frames, expecting the counter nonce in sequence.
pub struct FrameReader {
    cipher: ChaCha20Poly1305,
    counter: u64,
    poisoned: bool,
    max_len: usize,
}

impl FrameReader {
    /// `max_len` is the largest declared ciphertext length accepted; a length outside
    /// `TAG_LEN..=max_len` is refused before any allocation, body read or decryption.
    pub fn new(key: &[u8; 32], max_len: usize) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new(key.into()),
            counter: 0,
            poisoned: false,
            max_len,
        }
    }

    /// Reads and decrypts one frame.
    ///
    /// Any `Err` leaves the stream unusable (bytes may be half-consumed): the reader is
    /// poisoned, later calls fail without touching `r`, and the connection must be dropped.
    pub fn read<R: Read>(&mut self, r: &mut R) -> io::Result<Vec<u8>> {
        if self.poisoned {
            return Err(poisoned());
        }
        let result = self.read_inner(r);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }

    fn read_inner<R: Read>(&mut self, r: &mut R) -> io::Result<Vec<u8>> {
        let mut len_bytes = [0u8; 4];
        r.read_exact(&mut len_bytes)?;
        let len = u32::from_be_bytes(len_bytes) as usize;
        if len < TAG_LEN {
            return Err(invalid("frame is shorter than its tag"));
        }
        if len > self.max_len {
            return Err(invalid("frame exceeds the maximum size"));
        }
        let mut ciphertext = vec![0u8; len];
        r.read_exact(&mut ciphertext)?;
        let nonce_bytes = nonce_for(self.counter);
        let plaintext = self
            .cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
            .map_err(|_| invalid("frame failed to decrypt"))?;
        self.counter = self
            .counter
            .checked_add(1)
            .ok_or_else(|| io::Error::other("frame counter exhausted"))?;
        Ok(plaintext)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn key(b: u8) -> [u8; 32] {
        [b; 32]
    }

    fn encode(keys: &[u8; 32], payloads: &[&[u8]]) -> Vec<u8> {
        let mut w = FrameWriter::new(keys);
        let mut out = Vec::new();
        for p in payloads {
            w.write(&mut out, p).unwrap();
        }
        out
    }

    #[test]
    fn direction_keys_differ_and_are_deterministic() {
        let a = derive_direction_keys(&key(7));
        let b = derive_direction_keys(&key(7));
        assert_eq!(a.c2s, b.c2s);
        assert_eq!(a.s2c, b.s2c);
        assert_ne!(a.c2s, a.s2c);
        assert_ne!(a.c2s, derive_direction_keys(&key(8)).c2s);
    }

    #[test]
    fn a_hundred_frames_round_trip_in_order() {
        let k = key(1);
        let mut w = FrameWriter::new(&k);
        let mut buf = Vec::new();
        for i in 0..100u32 {
            w.write(&mut buf, &i.to_be_bytes()).unwrap();
        }
        let mut r = FrameReader::new(&k, MAX_MIRROR_FRAME);
        let mut cur = Cursor::new(buf);
        for i in 0..100u32 {
            assert_eq!(r.read(&mut cur).unwrap(), i.to_be_bytes());
        }
    }

    #[test]
    fn a_replayed_frame_fails_to_decrypt() {
        let k = key(2);
        let one = encode(&k, &[b"hello"]);
        let mut twice = one.clone();
        twice.extend_from_slice(&one);
        let mut r = FrameReader::new(&k, MAX_MIRROR_FRAME);
        let mut cur = Cursor::new(twice);
        assert_eq!(r.read(&mut cur).unwrap(), b"hello");
        let err = r.read(&mut cur).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn swapped_frames_fail_to_decrypt() {
        let k = key(3);
        let f0 = encode(&k, &[b"first"]);
        // The second frame, written with the counter at 1.
        let both = encode(&k, &[b"first", b"second"]);
        let f1 = both[f0.len()..].to_vec();
        let mut swapped = f1;
        swapped.extend_from_slice(&f0);
        let mut r = FrameReader::new(&k, MAX_MIRROR_FRAME);
        let err = r.read(&mut Cursor::new(swapped)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_frame_written_c2s_cannot_be_read_as_s2c() {
        let keys = derive_direction_keys(&key(4));
        let bytes = encode(&keys.c2s, &[b"reflect me"]);
        let mut r = FrameReader::new(&keys.s2c, MAX_MIRROR_FRAME);
        let err = r.read(&mut Cursor::new(bytes.clone())).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        let mut ok = FrameReader::new(&keys.c2s, MAX_MIRROR_FRAME);
        assert_eq!(ok.read(&mut Cursor::new(bytes)).unwrap(), b"reflect me");
    }

    #[test]
    fn an_oversized_length_is_refused_before_allocating() {
        let header = ((MAX_MIRROR_FRAME + 1) as u32).to_be_bytes().to_vec();
        let mut cur = Cursor::new(header);
        let mut r = FrameReader::new(&key(5), MAX_MIRROR_FRAME);
        let err = r.read(&mut cur).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert_eq!(cur.position(), 4);
    }

    /// Panics if anything beyond the first `allowed` bytes is read.
    struct PanicAfter {
        data: Vec<u8>,
        pos: usize,
        allowed: usize,
    }

    impl Read for PanicAfter {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            assert!(
                self.pos < self.allowed,
                "read past the allowed header bytes"
            );
            let n = buf
                .len()
                .min(self.allowed - self.pos)
                .min(self.data.len() - self.pos);
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    #[test]
    fn a_length_below_the_tag_is_refused_before_the_body() {
        for len in 0..TAG_LEN as u32 {
            let mut src = PanicAfter {
                data: len.to_be_bytes().to_vec(),
                pos: 0,
                allowed: 4,
            };
            let mut r = FrameReader::new(&key(5), MAX_MIRROR_FRAME);
            let err = r.read(&mut src).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            // The message proves the length check fired, not a later decrypt failure.
            assert!(
                err.to_string().contains("shorter than its tag"),
                "len {len}: {err}"
            );
            assert_eq!(src.pos, 4);
        }
    }

    #[test]
    fn a_length_above_max_len_is_refused_without_reading_the_body() {
        let mut src = PanicAfter {
            data: ((MAX_MESSAGE_FRAME + 1) as u32).to_be_bytes().to_vec(),
            pos: 0,
            allowed: 4,
        };
        let mut r = FrameReader::new(&key(5), MAX_MESSAGE_FRAME);
        let err = r.read(&mut src).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert_eq!(src.pos, 4);
    }

    #[test]
    fn the_message_cap_is_smaller_than_the_mirror_cap() {
        assert_eq!(MAX_MESSAGE_FRAME, 256 * 1024);
        assert_eq!(MAX_MIRROR_FRAME, 4 * 1024 * 1024);
        let k = key(11);
        let big = vec![7u8; 300 * 1024];
        let bytes = encode(&k, &[&big]);
        let err = FrameReader::new(&k, MAX_MESSAGE_FRAME)
            .read(&mut Cursor::new(bytes.clone()))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        let got = FrameReader::new(&k, MAX_MIRROR_FRAME)
            .read(&mut Cursor::new(bytes))
            .unwrap();
        assert_eq!(got, big);
    }

    #[test]
    fn a_mirror_reader_reads_a_one_mib_frame() {
        let k = key(12);
        let big = vec![0xABu8; 1024 * 1024];
        let bytes = encode(&k, &[&big]);
        let got = FrameReader::new(&k, MAX_MIRROR_FRAME)
            .read(&mut Cursor::new(bytes))
            .unwrap();
        assert_eq!(got.len(), 1024 * 1024);
        assert_eq!(got, big);
    }

    /// Accepts `fail_after` bytes in total, then fails every write.
    struct FailingSink {
        fail_after: usize,
        written: Vec<u8>,
    }

    impl Write for FailingSink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let room = self.fail_after - self.written.len();
            if room == 0 {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "sink full"));
            }
            let n = room.min(buf.len());
            self.written.extend_from_slice(&buf[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_failed_write_never_reuses_its_nonce() {
        let mut w = FrameWriter::new(&key(6));
        let mut sink = FailingSink {
            fail_after: 6,
            written: Vec::new(),
        };
        assert_eq!(w.counter(), 0);
        let err = w.write(&mut sink, b"first plaintext").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert_eq!(sink.written.len(), 6);
        // The nonce for the failed frame was spent before any byte left.
        assert_eq!(w.counter(), 1);
        // A retry is refused, so nothing is ever encrypted under that nonce again.
        assert!(w.write(&mut Vec::new(), b"second plaintext").is_err());
        assert_eq!(w.counter(), 1);
    }

    #[test]
    fn a_poisoned_stream_refuses_further_frames() {
        let mut w = FrameWriter::new(&key(9));
        let mut sink = FailingSink {
            fail_after: 2,
            written: Vec::new(),
        };
        assert!(w.write(&mut sink, b"x").is_err());
        let mut out = Vec::new();
        let err = w.write(&mut out, b"y").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("poisoned"));
        assert!(out.is_empty());

        let good = encode(&key(9), &[b"one", b"two"]);
        let mut r = FrameReader::new(&key(10), MAX_MIRROR_FRAME);
        let mut cur = Cursor::new(good);
        assert!(r.read(&mut cur).is_err());
        let pos = cur.position();
        let err = r.read(&mut cur).unwrap_err();
        assert!(err.to_string().contains("poisoned"));
        assert_eq!(cur.position(), pos);
    }
}
