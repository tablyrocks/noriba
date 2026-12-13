//! The initiator side of the handshake (spec 5.2, order 0-5, bare and ticket branches).

use super::*;
use crate::cpace::Initiator as CpaceInitiator;
use crate::crypto::MasterKey;
use crate::ticket::{OFFER_EXT_LEN, OfferExt, ack_proof, offer_proof};
use rand::RngCore;
use std::io::Write;

/// Dials nothing itself: the caller connected `stream` and decided `plan` beforehand (order 0). A bare plan's
/// send lease is spent only when the responder's tag does not match (the one counted guess); every other end
/// drops it, which refunds. A ticketed plan holds no lease: it offers its ticket copy and counter, and every
/// failure on that path reports `ticketed: true`.
/// `ends` must be taken from the same socket as `stream` (`Endpoints::of_initiator`): the handshake binds the
/// transcript to them, and `Endpoints` is `Copy`, so nothing but the caller keeps the two together.
#[allow(clippy::too_many_arguments)]
pub fn initiate<S: Read + Write>(
    stream: &mut S,
    ends: Endpoints,
    key: &MasterKey,
    ci: &[u8],
    kind: Kind,
    own: InstanceId,
    expect: Option<InstanceId>,
    plan: OfferPlan,
    tickets: &dyn TicketPolicy,
) -> Result<Session, HandshakeFailure> {
    let epoch = tickets.epoch();
    match plan {
        OfferPlan::Ticketed { ticket, counter } => run(
            stream,
            ends,
            key,
            ci,
            kind,
            own,
            expect,
            Some((&ticket, counter, tickets)),
            epoch,
        ),
        OfferPlan::Bare(lease) => {
            match run(stream, ends, key, ci, kind, own, expect, None, epoch) {
                Err(f) if f.error == HandshakeError::BadTag => {
                    lease.spend();
                    Err(f)
                }
                other => {
                    drop(lease);
                    other
                }
            }
        }
    }
}

fn failure(error: HandshakeError, tags_verified: bool, ticketed: bool) -> HandshakeFailure {
    HandshakeFailure {
        error,
        ticketed,
        stage: Stage::AfterMsg1,
        tags_verified,
    }
}

/// The ticket this connection offers: its copy, the counter taken before connecting and the policy that
/// learns of the ack proof.
type Offer<'a> = (&'a TicketCopy, u64, &'a dyn TicketPolicy);

#[allow(clippy::too_many_arguments)]
fn run<S: Read + Write>(
    stream: &mut S,
    ends: Endpoints,
    key: &MasterKey,
    ci: &[u8],
    kind: Kind,
    own: InstanceId,
    expect: Option<InstanceId>,
    offer: Option<Offer>,
    epoch: u64,
) -> Result<Session, HandshakeFailure> {
    let ticketed = offer.is_some();
    let early = |e| failure(e, false, ticketed);
    let mut sid = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut sid);
    let mut ad_a = [0u8; AD_LEN];
    ad_a[0] = kind as u8;
    ad_a[1..].copy_from_slice(&own);
    let (ya, state) = CpaceInitiator::start(key.as_bytes(), ci, &sid, &ad_a)
        .map_err(|_| early(HandshakeError::Protocol))?;

    // msg1: offer = 0, or offer = 1 and the extension, whose proof binds sid, ADa and Ya.
    let ext_bytes = offer.map(|(t, counter, _)| {
        OfferExt {
            ticket_id: t.id,
            counter,
            proof: offer_proof(&t.secret, ci, counter, &sid, &ad_a, &ya),
        }
        .encode()
    });
    let mut msg1 = Vec::with_capacity(MSG1_LEN + OFFER_EXT_LEN);
    msg1.extend_from_slice(MAGIC);
    msg1.extend_from_slice(&sid);
    msg1.push(AD_LEN as u8);
    msg1.extend_from_slice(&ad_a);
    msg1.extend_from_slice(&ya);
    msg1.push(u8::from(ticketed));
    if let Some(e) = &ext_bytes {
        msg1.extend_from_slice(e);
    }
    stream
        .write_all(&msg1)
        .and_then(|()| stream.flush())
        .map_err(|e| early(io_kind(e)))?;

    // 1. magic first (a legacy nonce is never taken for a type), then a type the offer allows.
    let mut count = 0;
    let mut head = [0u8; 5];
    read_counted(stream, &mut head[..4], &mut count).map_err(early)?;
    if &head[..4] != MAGIC {
        return Err(early(HandshakeError::Protocol));
    }
    read_counted(stream, &mut head[4..], &mut count).map_err(early)?;
    match (ticketed, head[4]) {
        (false, 0x01) | (true, 0x02) => {}
        // A refusal is not authenticated: it changes nothing here (the caller moves on to its next plan).
        (true, 0x03) => return Err(early(HandshakeError::Rejected)),
        // offer = 0 allows 0x01 only; offer = 1 allows 0x02 and 0x03 only (a ticket offered but a bare
        // answer means the ticket part was stripped on the way). No Ta is sent for any of them.
        _ => return Err(early(HandshakeError::Protocol)),
    }
    let mut body = [0u8; AD_LEN + SHARE_LEN + 32 + 32];
    let body = &mut body[..AD_LEN + SHARE_LEN + 32 + if ticketed { 32 } else { 0 }];
    read_counted(stream, body, &mut count).map_err(early)?;
    let (ad_b, rest) = body.split_at(AD_LEN);
    let (yb, rest) = rest.split_at(SHARE_LEN);
    let (ack, tb) = rest.split_at(rest.len() - 32);
    if ad_b[0] != kind as u8 {
        return Err(early(HandshakeError::Protocol));
    }

    // 2. type 0x02: the ack proof shows the peer holds the ticket. A wrong one closes the connection before
    // Tb is looked at and changes nothing. A valid one is marked "used" at once (before Tb), because it
    // proves the peer has the ticket whatever happens next.
    if let Some((t, _, tickets)) = offer {
        let ext = ext_bytes.as_ref().expect("an offer has its extension");
        let expected = ack_proof(&t.secret, ci, ext, &sid, &ad_a, &ya, ad_b, yb);
        if !verify_tag(&expected, ack) {
            return Err(early(HandshakeError::Protocol));
        }
        tickets.mark_used(&t.id, epoch);
    }

    // 3. Yb, then Tb. The peer's instance is not looked at before the tag.
    let isk = state
        .finish(yb, ad_b)
        .map_err(|_| early(HandshakeError::Protocol))?;
    let keys = derive_keys(&isk);
    let t = Transcript {
        offer: u8::from(ticketed),
        msg2_type: head[4],
        ends,
        ya: &ya,
        ad_a: &ad_a,
        yb,
        ad_b,
        offer_ext: ext_bytes.as_ref().map_or(&[][..], |e| &e[..]),
        ack_proof: ack,
    };
    if !verify_tag(&tag_r(&keys.kc_r, &t), tb) {
        return Err(early(HandshakeError::BadTag));
    }

    // 4. Tb is valid: Ta is always sent, whoever the peer turns out to be.
    let ta = tag_i(&keys.kc_i, &t);
    stream
        .write_all(&ta)
        .and_then(|()| stream.flush())
        .map_err(|e| failure(io_kind(e), true, ticketed))?;

    // 5. Only now the peer's instance.
    let mut peer = [0u8; 16];
    peer.copy_from_slice(&ad_b[1..]);
    // SelfPeer before WrongPeer is deliberate: with peer == own the address is this instance, whatever was expected.
    if peer == own {
        return Err(failure(HandshakeError::SelfPeer, true, ticketed));
    }
    if expect.is_some_and(|x| x != peer) {
        return Err(failure(HandshakeError::WrongPeer, true, ticketed));
    }
    let mut session = make_session(&keys, true, kind, peer, epoch);
    session.ticketed = ticketed;
    Ok(session)
}
