//! The responder side of the handshake (spec 5.2, order 1-8, bare and ticket branches).

use super::*;
use crate::cpace::Responder as CpaceResponder;
use crate::crypto::MasterKey;
use crate::ticket::{OFFER_EXT_LEN, OfferExt, ack_proof, offer_proof};
use std::io::Write;

/// `full` is the length msg1 has to reach (the offer extension included), so a short extension is
/// `PartialMsg1`, not `AfterMsg1`.
fn failure(
    error: HandshakeError,
    count: usize,
    full: usize,
    ticketed: bool,
    tags_verified: bool,
) -> HandshakeFailure {
    let stage = match count {
        0 => Stage::BeforeMsg1Byte,
        n if n < full => Stage::PartialMsg1,
        _ => Stage::AfterMsg1,
    };
    HandshakeFailure {
        error,
        ticketed,
        stage,
        tags_verified,
    }
}

/// Spec 5.2 step 3: whether the offered ticket is accepted. The id lookup and the proof are checked outside
/// any policy lock (the proof compare is constant time); only then `accept_offer` takes the lock to check the
/// ticket, the epoch and the window and to mark both. A refusal changes nothing: a wrong proof never reaches
/// `accept_offer`, so it cannot move the window. Returns the ticket secret for the ack proof.
fn check_offer(
    tickets: &dyn TicketPolicy,
    ci: &[u8],
    sid: &[u8; 16],
    ad_a: &[u8],
    ya: &[u8],
    ext: &OfferExt,
) -> Option<Zeroizing<[u8; 32]>> {
    let peer: InstanceId = ad_a[1..].try_into().expect("AD is 17 bytes");
    let (copy, epoch) = tickets.ticket_for_offer(&ext.ticket_id, &peer)?;
    let expected = offer_proof(&copy.secret, ci, ext.counter, sid, ad_a, ya);
    if !verify_tag(&expected, &ext.proof) {
        return None;
    }
    tickets
        .accept_offer(&ext.ticket_id, epoch, ext.counter)
        .then_some(copy.secret)
}

/// Answers one connection. The gate's lease is spent when msg2 was started and no valid Ta followed (also
/// when nothing could be written), refunded on a valid Ta, and never taken when msg1 is refused earlier or
/// the offered ticket is refused (type 0x03: no Yb, no Tb, no gate call).
/// No encrypted frame is written here at all: the caller writes the first one after a valid Ta.
/// `ends` must be taken from the same socket as `stream` (`Endpoints::of_responder`): the handshake binds the
/// transcript to them, and `Endpoints` is `Copy`, so nothing but the caller keeps the two together.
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
    read_counted(stream, &mut msg1[..4], &mut count)
        .map_err(|e| failure(e, count, MSG1_LEN, false, false))?;
    if &msg1[..4] != MAGIC {
        return Err(failure(
            HandshakeError::Protocol,
            count,
            MSG1_LEN,
            false,
            false,
        ));
    }
    read_counted(stream, &mut msg1[4..], &mut count)
        .map_err(|e| failure(e, count, MSG1_LEN, false, false))?;
    let sid: [u8; 16] = msg1[4..20].try_into().expect("16 bytes");
    let (ad_a, ya, offer) = (&msg1[21..38], &msg1[38..70], msg1[70]);
    let kind = kind_from(ad_a[0]).filter(|k| accept.contains(k));
    let (Some(kind), 0 | 1, AD_LEN) = (kind, offer, usize::from(msg1[20])) else {
        return Err(failure(
            HandshakeError::Protocol,
            count,
            MSG1_LEN,
            false,
            false,
        ));
    };
    // offer = 1 carries the 56-byte extension; a stream that ends inside it is still a partial msg1.
    let offered = offer == 1;
    let full = MSG1_LEN + if offered { OFFER_EXT_LEN } else { 0 };
    let mut ext_bytes = [0u8; OFFER_EXT_LEN];
    if offered {
        read_counted(stream, &mut ext_bytes, &mut count)
            .map_err(|e| failure(e, count, full, false, false))?;
    }
    let bad = |e| failure(e, count, full, false, false);

    // 2. Ya is decoded here (a cheap check), the run itself comes after the offer: an offer that is refused
    // costs the responder no hash to curve and no scalar multiplication.
    CpaceResponder::check_ya(ya).map_err(|_| bad(HandshakeError::Protocol))?;

    // 3. An offered ticket: accepted, or refused with a 5-byte type 0x03 and a close. Nothing of the CPace
    // answer (Yb, Tb) leaves the process, so a refusal gives a guesser nothing, and nothing in the policy
    // changed. The error is `Rejected` with `ticketed: true` so the caller counts nothing for it.
    let secret = if offered {
        let ext = OfferExt::decode(&ext_bytes);
        let Some(secret) = check_offer(tickets, ci, &sid, ad_a, ya, &ext) else {
            let mut refusal = [0u8; 5];
            refusal[..4].copy_from_slice(MAGIC);
            refusal[4] = 0x03;
            // A refusal that cannot be written is the same refusal.
            let _ = stream.write_all(&refusal).and_then(|()| stream.flush());
            return Err(failure(HandshakeError::Rejected, count, full, true, false));
        };
        Some(secret)
    } else {
        None
    };
    // 4. The CPace run and the keys.
    let mut ad_b = [0u8; AD_LEN];
    ad_b[0] = kind as u8;
    ad_b[1..].copy_from_slice(&own);
    let bad = |e| failure(e, count, full, offered, false);
    let (yb, isk) = CpaceResponder::respond(ya, key.as_bytes(), ci, &sid, ad_a, &ad_b)
        .map_err(|_| bad(HandshakeError::Protocol))?;
    let keys = derive_keys(&isk);
    let ack = secret
        .as_ref()
        .map(|s| ack_proof(s, ci, &ext_bytes, &sid, ad_a, ya, &ad_b, &yb));
    let msg2_type = if offered { 0x02 } else { 0x01 };
    let t = Transcript {
        offer: u8::from(offered),
        msg2_type,
        ends,
        ya,
        ad_a,
        yb: &yb,
        ad_b: &ad_b,
        offer_ext: if offered { &ext_bytes } else { &[] },
        ack_proof: ack.as_ref().map_or(&[][..], |a| &a[..]),
    };

    // 5. Handshake slot (and receive-budget hold unless ticketed); refused means nothing is written.
    let mut lease = gate
        .begin(offered)
        .map_err(|()| bad(HandshakeError::Refused))?;

    // 6. msg2: from here on every error is a failure, even a partial write.
    let mut msg2 = Vec::with_capacity(5 + AD_LEN + 3 * SHARE_LEN);
    msg2.extend_from_slice(MAGIC);
    msg2.push(msg2_type);
    msg2.extend_from_slice(&ad_b);
    msg2.extend_from_slice(&yb);
    if let Some(a) = &ack {
        msg2.extend_from_slice(a);
    }
    msg2.extend_from_slice(&tag_r(&keys.kc_r, &t));
    // No fallible step may go between `gate.begin` and `msg2_write_started`: a failure there would drop an
    // unstarted lease (a refund) and needs its own settlement test.
    lease.msg2_write_started();
    stream
        .write_all(&msg2)
        .and_then(|()| stream.flush())
        .map_err(|_| bad(HandshakeError::Abandoned))?;

    // 7. Ta: whatever stops it from arriving is `Abandoned`; a wrong one is `BadTag`. Dropping the lease on
    // either path spends it.
    let mut ta = [0u8; 32];
    read_counted(stream, &mut ta, &mut 0).map_err(|_| bad(HandshakeError::Abandoned))?;
    if !verify_tag(&tag_i(&keys.kc_i, &t), &ta) {
        return Err(bad(HandshakeError::BadTag));
    }

    // 8. Valid Ta: the guess is settled (refund); only then the peer's instance.
    lease.succeed();
    let mut peer = [0u8; 16];
    peer.copy_from_slice(&ad_a[1..]);
    if peer == own {
        return Err(failure(
            HandshakeError::SelfPeer,
            count,
            full,
            offered,
            true,
        ));
    }
    // 9. No frame was written above; the session's writer is the caller's to use.
    let mut session = make_session(&keys, false, kind, peer, epoch);
    session.ticketed = offered;
    Ok(session)
}
