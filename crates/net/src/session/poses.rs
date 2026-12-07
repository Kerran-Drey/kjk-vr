//! The VR fork's (kjk VR) live side channel: each player's tracked pose
//! (head and hands, coded by the game; opaque here) and the host's 1:1
//! combat tuning. Neither is part of the world: no snapshot, save or hash
//! holds them, so a pose lost or late changes nothing the world does.
//!
//! ```text
//! own     = the pose's bytes                        (client to host)
//! others  = count u8, (seat u8, len u8, bytes)*     (host to client,
//!           every player's pose but the receiver's, seats rising)
//! ```
//!
//! A client sends its pose at most every `EVERY_US` (`Client::pose`); the
//! host keeps each seat's newest and sends the others' with each snapshot
//! frame. A pose older than `STALE_US` is dropped on both sides (a
//! player who stopped sending one: no headset, or left).

use crate::NetTime;
use crate::wire::{Reader, WireError};
use sim::Seat;

/// The longest pose a player sends (bytes).
pub const MOST_POSE: usize = 96;
/// The longest tuning the host shares (bytes).
pub const MOST_TUNING: usize = 256;
/// How often a client sends its pose at most (µs): 30 a second.
pub const EVERY_US: u64 = 33_000;
/// A pose this old (µs) is dropped.
pub const STALE_US: u64 = 1_000_000;

/// A pose kept: whose, its bytes and when it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pose {
    pub seat: Seat,
    pub bytes: Vec<u8>,
    pub at: NetTime,
}

/// The other players' poses as the host sends them.
pub fn put_others(out: &mut Vec<u8>, poses: &[(Seat, &[u8])]) {
    out.push(poses.len().min(usize::from(u8::MAX)) as u8);
    for (seat, bytes) in poses.iter().take(usize::from(u8::MAX)) {
        out.push(seat.0);
        out.push(bytes.len() as u8);
        out.extend_from_slice(bytes);
    }
}

/// The other players' poses from the host's frame.
pub fn read_others(payload: &[u8]) -> Result<Vec<(Seat, Vec<u8>)>, WireError> {
    let mut input = Reader::new(payload);
    let count = input.u8("poses")?;
    let mut out = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let seat = Seat(input.u8("pose seat")?);
        let len = usize::from(input.u8("pose length")?);
        if len > MOST_POSE {
            return Err(WireError::Invalid { what: "pose" });
        }
        out.push((seat, input.take(len, "pose")?.to_vec()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_others_poses_come_back_as_sent() {
        let mut out = Vec::new();
        put_others(&mut out, &[(Seat(0), &[1, 2, 3]), (Seat(2), &[])]);
        let back = read_others(&out).unwrap();
        assert_eq!(back, vec![(Seat(0), vec![1, 2, 3]), (Seat(2), vec![])]);
        assert!(read_others(&out[..out.len() - 2]).is_err());
    }
}
