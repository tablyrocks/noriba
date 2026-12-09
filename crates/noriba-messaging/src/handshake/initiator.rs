//! The initiator side of the handshake (spec 5.2, order 0-5, bare branch).

use super::*;
use crate::cpace::Initiator as CpaceInitiator;
use crate::crypto::MasterKey;
use rand::RngCore;
use std::io::Write;

/// Dials nothing itself: the caller connected `stream` and decided `plan` beforehand (order 0). A bare plan's
/// send lease is spent only when the responder's tag does not match (the one counted guess); every other end
/// drops it, which refunds. `Ticketed` is refused until the ticket path exists (Task 8).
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
    let lease = match plan {
        OfferPlan::Bare(lease) => lease,
        OfferPlan::Ticketed { .. } => {
            return Err(HandshakeFailure {
                error: HandshakeError::Protocol,
                ticketed: true,
                stage: Stage::AfterMsg1,
                tags_verified: false,
            });
        }
    };
    let epoch = tickets.epoch();
    match run(stream, ends, key, ci, kind, own, expect, epoch) {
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

fn failure(error: HandshakeError, tags_verified: bool) -> HandshakeFailure {
    HandshakeFailure {
        error,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified,
    }
}

#[allow(clippy::too_many_arguments)]
fn run<S: Read + Write>(
    stream: &mut S,
    ends: Endpoints,
    key: &MasterKey,
    ci: &[u8],
    kind: Kind,
    own: InstanceId,
    expect: Option<InstanceId>,
    epoch: u64,
) -> Result<Session, HandshakeFailure> {
    let early = |e| failure(e, false);
    let mut sid = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut sid);
    let mut ad_a = [0u8; AD_LEN];
    ad_a[0] = kind as u8;
    ad_a[1..].copy_from_slice(&own);
    let (ya, state) = CpaceInitiator::start(key.as_bytes(), ci, &sid, &ad_a)
        .map_err(|_| early(HandshakeError::Protocol))?;

    // msg1 (bare: offer = 0).
    let mut msg1 = Vec::with_capacity(MSG1_LEN);
    msg1.extend_from_slice(MAGIC);
    msg1.extend_from_slice(&sid);
    msg1.push(AD_LEN as u8);
    msg1.extend_from_slice(&ad_a);
    msg1.extend_from_slice(&ya);
    msg1.push(0);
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
    if head[4] != 0x01 {
        // offer = 0 allows 0x01 only; 0x03 (a refusal) is a refusal of an offer we never made.
        return Err(early(HandshakeError::Protocol));
    }
    let mut body = [0u8; AD_LEN + SHARE_LEN + 32];
    read_counted(stream, &mut body, &mut count).map_err(early)?;
    let (ad_b, rest) = body.split_at(AD_LEN);
    let (yb, tb) = rest.split_at(SHARE_LEN);
    if ad_b[0] != kind as u8 {
        return Err(early(HandshakeError::Protocol));
    }

    // 3. Yb, then Tb. The peer's instance is not looked at before the tag.
    let isk = state
        .finish(yb, ad_b)
        .map_err(|_| early(HandshakeError::Protocol))?;
    let keys = derive_keys(&isk);
    let t = Transcript {
        offer: 0,
        msg2_type: 0x01,
        ends,
        ya: &ya,
        ad_a: &ad_a,
        yb,
        ad_b,
        offer_ext: &[],
        ack_proof: &[],
    };
    if !verify_tag(&tag_r(&keys.kc_r, &t), tb) {
        return Err(early(HandshakeError::BadTag));
    }

    // 4. Tb is valid: Ta is always sent, whoever the peer turns out to be.
    let ta = tag_i(&keys.kc_i, &t);
    stream
        .write_all(&ta)
        .and_then(|()| stream.flush())
        .map_err(|e| failure(io_kind(e), true))?;

    // 5. Only now the peer's instance.
    let mut peer = [0u8; 16];
    peer.copy_from_slice(&ad_b[1..]);
    // SelfPeer before WrongPeer is deliberate: with peer == own the address is this instance, whatever was expected.
    if peer == own {
        return Err(failure(HandshakeError::SelfPeer, true));
    }
    if expect.is_some_and(|x| x != peer) {
        return Err(failure(HandshakeError::WrongPeer, true));
    }
    Ok(make_session(&keys, true, kind, peer, epoch))
}
