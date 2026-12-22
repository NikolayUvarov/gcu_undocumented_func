//! The active-only power sequence observed before WCN startup on frost (100005-MOB-0045).
use crate::qcom_ipc::{
    glink::{Event, Glink},
    glink_rpm,
    rpm::{
        self, Kvp, Request, KEY_KHZ, KEY_SWEN, KEY_UV, KEY_VLVL, RES_CLK1, RES_IPA, RES_LDOA,
        RES_RWCX, RES_RWMX, SET_ACTIVE,
    },
    shm::{Doorbell, Fifo, Shared},
};

type Vote = (u32, u32, &'static [Kvp]);
const VOTES: &[Vote] = &[
    (
        RES_RWCX,
        0,
        &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_VLVL, 256)],
    ),
    (
        RES_RWMX,
        0,
        &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_VLVL, 256)],
    ),
    (RES_CLK1, 1, &[Kvp::new(KEY_KHZ, 200_000)]),
    (RES_CLK1, 0, &[Kvp::new(KEY_KHZ, 75_000)]),
    (RES_IPA, 0, &[Kvp::new(KEY_KHZ, 150_000)]),
    (
        RES_LDOA,
        8,
        &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 640_000)],
    ),
    (
        RES_LDOA,
        16,
        &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 1_800_000)],
    ),
    (
        RES_LDOA,
        17,
        &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 1_304_000)],
    ),
    (
        RES_LDOA,
        23,
        &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 3_000_000)],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Layout,
    NotFresh,
    Protocol,
    OpenTimeout,
    Transport(u32),
    Refused(u32),
    UnexpectedReply(u32),
    Timeout(u32),
}

fn fifo(offset: usize) -> Fifo {
    Fifo {
        tail: offset,
        head: offset + 4,
        data: offset + 8,
        length: 0x6f8,
    }
}

// Frost DSI uses two RPM-managed rails. Request active enables only, without a voltage vote.
const DISPLAY: &[Vote] = &[
    (RES_LDOA, 12, &[Kvp::new(KEY_SWEN, 1)]),
    (RES_LDOA, 18, &[Kvp::new(KEY_SWEN, 1)]),
];

pub(crate) fn votes(keep_display: bool) -> impl Iterator<Item = Vote> {
    VOTES.iter().chain(if keep_display { DISPLAY } else { &[] }).copied()
}

// Validate both exact AP windows before the first FIFO access. Other processors' windows can fault.
pub fn start(
    ram: impl Shared,
    bell: impl Doorbell,
    keep_display: bool,
    mut wait_ms: impl FnMut(),
) -> Result<usize, Error> {
    if ram.len() != 0x7000 {
        return Err(Error::Layout);
    }
    let mut link = glink_rpm::open_link(ram, bell).map_err(|_| Error::Layout)?;
    if link.tx != fifo(0x200) || link.rx != fifo(0x900) {
        return Err(Error::Layout);
    }
    if link.shm.read32(link.tx.head) != 0
        || link.shm.read32(link.tx.tail) != 0
        || link.shm.read32(link.rx.tail) != 0
        || !matches!(link.shm.read32(link.rx.head), 0 | 8)
    {
        return Err(Error::NotFresh);
    }
    let mut glink = Glink::<1024>::new(true);
    glink.start(&mut link).map_err(|_| Error::Protocol)?;
    let mut channel = None;
    for _ in 0..2000 {
        match glink.poll_one(&mut link).map_err(|_| Error::Protocol)? {
            Some(Event::VersionReady { version: 1, .. }) if channel.is_none() => {
                channel = Some(
                    glink
                        .open_channel(&mut link, rpm::CHANNEL_NAME.as_bytes())
                        .map_err(|_| Error::Protocol)?,
                );
            }
            Some(Event::VersionReady { .. } | Event::ChannelClosed { .. } | Event::Data { .. }) => {
                return Err(Error::Protocol);
            }
            _ => {}
        }
        if channel.is_some_and(|c| glink.is_channel_open(c)) {
            break;
        }
        wait_ms();
    }
    let ch = channel
        .filter(|&c| glink.is_channel_open(c))
        .ok_or(Error::OpenTimeout)?;
    let mut wire = [0u8; 64];
    for (idx, (resource_type, resource_id, kvps)) in votes(keep_display).enumerate() {
        let id = (idx + 1) as u32;
        let request = Request {
            msg_id: id,
            set: SET_ACTIVE,
            resource_type,
            resource_id,
            kvps,
        };
        let n = rpm::encode_request(&request, &mut wire).map_err(|_| Error::Protocol)?;
        glink
            .send(&mut link, ch, &wire[..n])
            .map_err(|_| Error::Transport(id))?;
        let mut accepted = false;
        for _ in 0..500 {
            match glink
                .poll_one(&mut link)
                .map_err(|_| Error::Transport(id))?
            {
                Some(Event::ChannelClosed { lcid }) if lcid == ch => {
                    return Err(Error::Transport(id))
                }
                Some(Event::Data { lcid, len }) if lcid == ch => {
                    let response = rpm::decode_response(glink.last_rx())
                        .map_err(|_| Error::UnexpectedReply(id))?;
                    if response.msg_id != id {
                        return Err(Error::UnexpectedReply(id));
                    }
                    if !response.is_ok() {
                        return Err(Error::Refused(id));
                    }
                    if len != 20 {
                        return Err(Error::UnexpectedReply(id));
                    }
                    accepted = true;
                    break;
                }
                _ => {}
            }
            wait_ms();
        }
        if !accepted {
            return Err(Error::Timeout(id));
        }
    }
    Ok(votes(keep_display).count())
}
