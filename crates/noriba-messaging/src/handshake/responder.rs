//! The responder side of the handshake (spec 5.2, order 1-8, bare branch).

use super::*;
use crate::cpace::Responder as CpaceResponder;
use crate::crypto::MasterKey;
use std::io::Write;

fn failure(error: HandshakeError, count: usize, tags_verified: bool) -> HandshakeFailure {
    let stage = match count {
        0 => Stage::BeforeMsg1Byte,
        n if n < MSG1_LEN => Stage::PartialMsg1,
        _ => Stage::AfterMsg1,
    };
    HandshakeFailure {
        error,
        ticketed: false,
        stage,
        tags_verified,
    }
}

/// Answers one connection. The gate's lease is spent when msg2 was started and no valid Ta followed (also
/// when nothing could be written), refunded on a valid Ta, and never taken when msg1 is refused earlier.
/// No encrypted frame is written here at all: the caller writes the first one after a valid Ta.
#[allow(clippy::too_many_arguments)]
pub fn respond<S: Read + Write>(
    stream: &mut S,
    ends: Endpoints,
    key: &MasterKey,
    ci: &[u8],
    accept: &[Kind],
    own: InstanceId,
    tickets: &dyn TicketPolicy,
    gate: &mut dyn ResponderGate,
) -> Result<Session, HandshakeFailure> {
    let epoch = tickets.epoch();
    let mut count = 0usize;

    // 1. magic (before anything else is read), AD length, kind, offer.
    let mut msg1 = [0u8; MSG1_LEN];
    read_counted(stream, &mut msg1[..4], &mut count).map_err(|e| failure(e, count, false))?;
    if &msg1[..4] != MAGIC {
        return Err(failure(HandshakeError::Protocol, count, false));
    }
    read_counted(stream, &mut msg1[4..], &mut count).map_err(|e| failure(e, count, false))?;
    let bad = |e| failure(e, count, false);
    let sid: [u8; 16] = msg1[4..20].try_into().expect("16 bytes");
    let (ad_a, ya, offer) = (&msg1[21..38], &msg1[38..70], msg1[70]);
    let kind = kind_from(ad_a[0]).filter(|k| accept.contains(k));
    // offer = 1 needs the ticket path (Task 8); until then anything but 0 is a protocol error.
    let (Some(kind), 0, AD_LEN) = (kind, offer, usize::from(msg1[20])) else {
        return Err(bad(HandshakeError::Protocol));
    };

    // 2. Ya: decoded and checked inside CPace.
    let mut ad_b = [0u8; AD_LEN];
    ad_b[0] = kind as u8;
    ad_b[1..].copy_from_slice(&own);
    let (yb, isk) = CpaceResponder::respond(ya, key.as_bytes(), ci, &sid, ad_a, &ad_b)
        .map_err(|_| bad(HandshakeError::Protocol))?;
    let keys = derive_keys(&isk);
    let t = Transcript {
        offer: 0,
        msg2_type: 0x01,
        ends,
        ya,
        ad_a,
        yb: &yb,
        ad_b: &ad_b,
        offer_ext: &[],
        ack_proof: &[],
    };

    // 4. Handshake slot (and receive-budget hold); refused means nothing is written.
    let mut lease = gate
        .begin(false)
        .map_err(|()| bad(HandshakeError::Refused))?;

    // 5. msg2: from here on every error is a failure, even a partial write.
    let mut msg2 = Vec::with_capacity(5 + AD_LEN + 2 * SHARE_LEN);
    msg2.extend_from_slice(MAGIC);
    msg2.push(0x01);
    msg2.extend_from_slice(&ad_b);
    msg2.extend_from_slice(&yb);
    msg2.extend_from_slice(&tag_r(&keys.kc_r, &t));
    // No fallible step may go between `gate.begin` and `msg2_write_started`: a failure there would drop an
    // unstarted lease (a refund) and needs its own settlement test.
    lease.msg2_write_started();
    stream
        .write_all(&msg2)
        .and_then(|()| stream.flush())
        .map_err(|_| bad(HandshakeError::Abandoned))?;

    // 6. Ta: whatever stops it from arriving is `Abandoned`; a wrong one is `BadTag`. Dropping the lease on
    // either path spends it.
    let mut ta = [0u8; 32];
    read_counted(stream, &mut ta, &mut 0).map_err(|_| bad(HandshakeError::Abandoned))?;
    if !verify_tag(&tag_i(&keys.kc_i, &t), &ta) {
        return Err(bad(HandshakeError::BadTag));
    }

    // 7. Valid Ta: the guess is settled (refund); only then the peer's instance.
    lease.succeed();
    let mut peer = [0u8; 16];
    peer.copy_from_slice(&ad_a[1..]);
    if peer == own {
        return Err(failure(HandshakeError::SelfPeer, count, true));
    }
    // 8. No frame was written above; the session's writer is the caller's to use.
    Ok(make_session(&keys, false, kind, peer, epoch))
}
