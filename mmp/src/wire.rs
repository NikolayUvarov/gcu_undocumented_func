//! Wire messages, JSON codecs and Server-Sent Event framing for `mmp/2` (950-COM-0001, 950-COM-0014).
//!
//! Every stored/relayed message carries an opaque `CipherEnvelope` (`dm`, `room_key`, or `room_msg`) rather than
//! plaintext `text`, and every account/contact/room member carries a signed `PublicBundle` (`Ed25519` + signed `X25519`).

use crate::e2ee::{
    CipherEnvelope, DirectCiphertext, MemberKeyWrap, PublicBundle, RoomCiphertext, RoomKeyDistribution,
};
use crate::json::{self, Value, Writer};
use crate::{
    check_version, hex, parse_hex12, parse_hex16, parse_hex32, parse_hex48, parse_hex64, parse_hex72, parse_hex8,
    parse_hex_vec, validate_account_name, validate_client_id, validate_conversation_id, validate_invite_token,
    validate_room_name, Error, Target, CIPHERTEXT_MAX, CIPHERTEXT_MIN, CONTACTS_MAX, EVENTS_BATCH_MAX,
    HISTORY_PAGE_MAX, ROOM_MEMBERS_MAX, SSE_EVENT_MAX, TEXT_MAX, VERSION,
};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

fn check_object_version(v: &Value) -> Result<(), Error> {
    if v.as_object().is_none() {
        return Err(Error::InvalidField("root"));
    }
    let ver = req_str(v, "version")?;
    check_version(ver)
}

fn req_str<'a>(v: &'a Value, field: &'static str) -> Result<&'a str, Error> {
    let Some(val) = v.get(field) else {
        return Err(Error::MissingField(field));
    };
    val.as_str().ok_or(Error::InvalidField(field))
}

fn req_u64(v: &Value, field: &'static str) -> Result<u64, Error> {
    let Some(val) = v.get(field) else {
        return Err(Error::MissingField(field));
    };
    val.as_u64().ok_or(Error::InvalidField(field))
}

fn req_bool(v: &Value, field: &'static str) -> Result<bool, Error> {
    let Some(val) = v.get(field) else {
        return Err(Error::MissingField(field));
    };
    val.as_bool().ok_or(Error::InvalidField(field))
}

fn req_array<'a>(v: &'a Value, field: &'static str) -> Result<&'a [Value], Error> {
    let Some(val) = v.get(field) else {
        return Err(Error::MissingField(field));
    };
    val.as_array().ok_or(Error::InvalidField(field))
}

fn req_obj<'a>(v: &'a Value, field: &'static str) -> Result<&'a Value, Error> {
    let Some(val) = v.get(field) else {
        return Err(Error::MissingField(field));
    };
    if val.as_object().is_some() {
        Ok(val)
    } else {
        Err(Error::InvalidField(field))
    }
}

pub fn write_public_bundle_fields(w: &mut Writer, b: &PublicBundle) {
    w.field_str("account", &b.account)
        .field_str("public_key", &hex(&b.public_key))
        .field_str("x25519_public", &hex(&b.x25519_public))
        .field_str("x25519_sig", &hex(&b.x25519_sig));
}

pub fn decode_public_bundle_fields(v: &Value) -> Result<PublicBundle, Error> {
    let b = PublicBundle {
        account: String::from(req_str(v, "account")?),
        public_key: parse_hex32(req_str(v, "public_key")?).ok_or(Error::InvalidHex("public_key"))?,
        x25519_public: parse_hex32(req_str(v, "x25519_public")?).ok_or(Error::InvalidHex("x25519_public"))?,
        x25519_sig: parse_hex64(req_str(v, "x25519_sig")?).ok_or(Error::InvalidHex("x25519_sig"))?,
    };
    b.verify()?;
    Ok(b)
}

pub fn write_envelope(w: &mut Writer, env: &CipherEnvelope) {
    w.begin_object().field_str("kind", env.kind_str());
    match env {
        CipherEnvelope::Direct(d) => {
            w.field_str("ephem_pk", &hex(&d.ephem_pk))
                .field_str("nonce", &hex(&d.nonce))
                .field_str("recipient_wrap", &hex(&d.recipient_wrap))
                .field_str("sender_wrap", &hex(&d.sender_wrap))
                .field_str("ciphertext", &hex(&d.ciphertext));
        }
        CipherEnvelope::RoomKey(rk) => {
            w.field_str("ephem_pk", &hex(&rk.ephem_pk))
                .field_str("key_id", &hex(&rk.key_id))
                .field_str("roster_hash", &hex(&rk.roster_hash))
                .key("wraps")
                .begin_array();
            for item in &rk.wraps {
                w.begin_object()
                    .field_str("account", &item.account)
                    .field_str("wrapped_key", &hex(&item.wrapped_key))
                    .end_object();
            }
            w.end_array();
        }
        CipherEnvelope::RoomMsg(rm) => {
            w.field_str("key_id", &hex(&rm.key_id))
                .field_str("nonce", &hex(&rm.nonce))
                .field_str("ciphertext", &hex(&rm.ciphertext));
        }
    }
    w.end_object();
}

fn decode_ciphertext_hex(s: &str) -> Result<Vec<u8>, Error> {
    if s.len() % 2 != 0 {
        return Err(Error::InvalidHex("ciphertext"));
    }
    let byte_len = s.len() / 2;
    if byte_len < CIPHERTEXT_MIN {
        return Err(Error::EmptyText);
    }
    if byte_len > CIPHERTEXT_MAX {
        return Err(Error::TextTooLong(byte_len - crate::e2ee::AEAD_TAG_LEN));
    }
    let bytes = parse_hex_vec(s, CIPHERTEXT_MAX).ok_or(Error::InvalidHex("ciphertext"))?;
    debug_assert!(bytes.len() <= TEXT_MAX + crate::e2ee::AEAD_TAG_LEN);
    Ok(bytes)
}

pub fn decode_envelope(v: &Value, to: &Target) -> Result<CipherEnvelope, Error> {
    if v.as_object().is_none() {
        return Err(Error::InvalidField("envelope"));
    }
    let env = match req_str(v, "kind")? {
        "dm" => {
            let d = DirectCiphertext {
                ephem_pk: parse_hex32(req_str(v, "ephem_pk")?).ok_or(Error::InvalidHex("ephem_pk"))?,
                nonce: parse_hex12(req_str(v, "nonce")?).ok_or(Error::InvalidHex("nonce"))?,
                recipient_wrap: parse_hex48(req_str(v, "recipient_wrap")?)
                    .ok_or(Error::InvalidHex("recipient_wrap"))?,
                sender_wrap: parse_hex48(req_str(v, "sender_wrap")?)
                    .ok_or(Error::InvalidHex("sender_wrap"))?,
                ciphertext: decode_ciphertext_hex(req_str(v, "ciphertext")?)?,
            };
            CipherEnvelope::Direct(d)
        }
        "room_key" => {
            let ephem_pk = parse_hex32(req_str(v, "ephem_pk")?).ok_or(Error::InvalidHex("ephem_pk"))?;
            let key_id = parse_hex8(req_str(v, "key_id")?).ok_or(Error::InvalidHex("key_id"))?;
            let roster_hash =
                parse_hex16(req_str(v, "roster_hash")?).ok_or(Error::InvalidHex("roster_hash"))?;
            let arr = req_array(v, "wraps")?;
            if arr.len() > ROOM_MEMBERS_MAX {
                return Err(Error::TooManyRoomMembers(arr.len()));
            }
            let mut wraps = Vec::with_capacity(arr.len());
            for item in arr {
                if item.as_object().is_none() {
                    return Err(Error::InvalidField("wraps"));
                }
                wraps.push(MemberKeyWrap {
                    account: String::from(req_str(item, "account")?),
                    wrapped_key: parse_hex72(req_str(item, "wrapped_key")?)
                        .ok_or(Error::InvalidHex("wrapped_key"))?,
                });
            }
            CipherEnvelope::RoomKey(RoomKeyDistribution {
                ephem_pk,
                key_id,
                roster_hash,
                wraps,
            })
        }
        "room_msg" => {
            let rm = RoomCiphertext {
                key_id: parse_hex8(req_str(v, "key_id")?).ok_or(Error::InvalidHex("key_id"))?,
                nonce: parse_hex12(req_str(v, "nonce")?).ok_or(Error::InvalidHex("nonce"))?,
                ciphertext: decode_ciphertext_hex(req_str(v, "ciphertext")?)?,
            };
            CipherEnvelope::RoomMsg(rm)
        }
        _ => return Err(Error::InvalidField("kind")),
    };
    env.validate_for_target(to)?;
    Ok(env)
}

// --- /mmp/2/register ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterRequest {
    pub bundle: PublicBundle,
    pub invite: String,
}

impl RegisterRequest {
    pub fn validate(&self) -> Result<(), Error> {
        self.bundle.verify()?;
        validate_invite_token(&self.invite)
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object().field_str("version", VERSION);
        write_public_bundle_fields(&mut w, &self.bundle);
        w.field_str("invite", &self.invite).end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let bundle = decode_public_bundle_fields(v)?;
        let invite = String::from(req_str(v, "invite")?);
        let req = Self { bundle, invite };
        req.validate()?;
        Ok(req)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterResponse {
    pub bundle: PublicBundle,
}

impl RegisterResponse {
    pub fn validate(&self) -> Result<(), Error> {
        self.bundle.verify()
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object().field_str("version", VERSION);
        write_public_bundle_fields(&mut w, &self.bundle);
        w.end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let bundle = decode_public_bundle_fields(v)?;
        Ok(Self { bundle })
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- /mmp/2/keys?account=<name> ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBundleResponse {
    pub bundle: PublicBundle,
}

impl KeyBundleResponse {
    pub fn validate(&self) -> Result<(), Error> {
        self.bundle.verify()
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object().field_str("version", VERSION);
        write_public_bundle_fields(&mut w, &self.bundle);
        w.end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        Ok(Self {
            bundle: decode_public_bundle_fields(v)?,
        })
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- /mmp/2/session & /mmp/2/session/answer ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionStartRequest {
    pub account: String,
}

impl SessionStartRequest {
    pub fn validate(&self) -> Result<(), Error> {
        validate_account_name(&self.account)
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("account", &self.account)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let req = Self {
            account: String::from(req_str(v, "account")?),
        };
        req.validate()?;
        Ok(req)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionChallenge {
    pub challenge_id: [u8; 16],
    pub challenge: [u8; 32],
    pub expires_in_s: u64,
}

impl SessionChallenge {
    pub fn validate(&self) -> Result<(), Error> {
        if self.expires_in_s == 0 || self.expires_in_s > 86_400 {
            return Err(Error::InvalidField("expires_in_s"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("challenge_id", &hex(&self.challenge_id))
            .field_str("challenge", &hex(&self.challenge))
            .field_u64("expires_in_s", self.expires_in_s)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let challenge_id = parse_hex16(req_str(v, "challenge_id")?).ok_or(Error::InvalidHex("challenge_id"))?;
        let challenge = parse_hex32(req_str(v, "challenge")?).ok_or(Error::InvalidHex("challenge"))?;
        let expires_in_s = req_u64(v, "expires_in_s")?;
        let resp = Self {
            challenge_id,
            challenge,
            expires_in_s,
        };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionAnswerRequest {
    pub account: String,
    pub challenge_id: [u8; 16],
    pub signature: [u8; 64],
}

impl SessionAnswerRequest {
    pub fn validate(&self) -> Result<(), Error> {
        validate_account_name(&self.account)
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("account", &self.account)
            .field_str("challenge_id", &hex(&self.challenge_id))
            .field_str("signature", &hex(&self.signature))
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let account = String::from(req_str(v, "account")?);
        let challenge_id = parse_hex16(req_str(v, "challenge_id")?).ok_or(Error::InvalidHex("challenge_id"))?;
        let signature = parse_hex64(req_str(v, "signature")?).ok_or(Error::InvalidHex("signature"))?;
        let req = Self {
            account,
            challenge_id,
            signature,
        };
        req.validate()?;
        Ok(req)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionToken {
    pub account: String,
    pub token: [u8; 32],
    pub lifetime_s: u64,
}

impl SessionToken {
    pub fn validate(&self) -> Result<(), Error> {
        validate_account_name(&self.account)?;
        if self.lifetime_s == 0 || self.lifetime_s > 30 * 86_400 {
            return Err(Error::InvalidField("lifetime_s"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("account", &self.account)
            .field_str("token", &hex(&self.token))
            .field_u64("lifetime_s", self.lifetime_s)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let account = String::from(req_str(v, "account")?);
        let token = parse_hex32(req_str(v, "token")?).ok_or(Error::InvalidHex("token"))?;
        let lifetime_s = req_u64(v, "lifetime_s")?;
        let resp = Self {
            account,
            token,
            lifetime_s,
        };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- /mmp/2/messages (E2EE CipherEnvelope only — server stores opaque ciphertext) ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendMessageRequest {
    pub to: Target,
    pub client_id: String,
    pub envelope: CipherEnvelope,
}

impl SendMessageRequest {
    pub fn validate(&self) -> Result<(), Error> {
        match &self.to {
            Target::Account(a) => validate_account_name(a)?,
            Target::Room(r) => validate_room_name(r)?,
        }
        validate_client_id(&self.client_id)?;
        self.envelope.validate_for_target(&self.to)
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("to", &self.to.to_wire())
            .field_str("client_id", &self.client_id)
            .key("envelope");
        write_envelope(&mut w, &self.envelope);
        w.end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        if v.get("text").is_some() {
            return Err(Error::InvalidField("text"));
        }
        let to = Target::parse(req_str(v, "to")?)?;
        let client_id = String::from(req_str(v, "client_id")?);
        let envelope = decode_envelope(req_obj(v, "envelope")?, &to)?;
        let req = Self {
            to,
            client_id,
            envelope,
        };
        req.validate()?;
        Ok(req)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendMessageResponse {
    pub conversation: String,
    pub seq: u64,
    pub event_id: u64,
    pub timestamp_s: u64,
    pub duplicate: bool,
}

impl SendMessageResponse {
    pub fn validate(&self) -> Result<(), Error> {
        validate_conversation_id(&self.conversation)?;
        if self.seq == 0 {
            return Err(Error::InvalidField("seq"));
        }
        if self.event_id == 0 {
            return Err(Error::InvalidField("event_id"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("conversation", &self.conversation)
            .field_u64("seq", self.seq)
            .field_u64("event_id", self.event_id)
            .field_u64("timestamp_s", self.timestamp_s)
            .field_bool("duplicate", self.duplicate)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let resp = Self {
            conversation: String::from(req_str(v, "conversation")?),
            seq: req_u64(v, "seq")?,
            event_id: req_u64(v, "event_id")?,
            timestamp_s: req_u64(v, "timestamp_s")?,
            duplicate: req_bool(v, "duplicate")?,
        };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- Stored messages, marks, /mmp/2/marks, /mmp/2/events, /mmp/2/history ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Delivered,
    Read,
}

impl MarkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MarkKind::Delivered => "delivered",
            MarkKind::Read => "read",
        }
    }

    pub fn parse(s: &str) -> Result<Self, Error> {
        match s {
            "delivered" => Ok(MarkKind::Delivered),
            "read" => Ok(MarkKind::Read),
            _ => Err(Error::InvalidField("kind")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredMessage {
    pub event_id: u64,
    pub conversation: String,
    pub seq: u64,
    pub from: String,
    pub to: Target,
    pub client_id: String,
    pub envelope: CipherEnvelope,
    pub timestamp_s: u64,
}

impl StoredMessage {
    pub fn validate(&self) -> Result<(), Error> {
        if self.event_id == 0 {
            return Err(Error::InvalidField("event_id"));
        }
        validate_conversation_id(&self.conversation)?;
        if self.seq == 0 {
            return Err(Error::InvalidField("seq"));
        }
        validate_account_name(&self.from)?;
        match &self.to {
            Target::Account(a) => validate_account_name(a)?,
            Target::Room(r) => validate_room_name(r)?,
        }
        validate_client_id(&self.client_id)?;
        self.envelope.validate_for_target(&self.to)
    }

    pub fn write_fields(&self, w: &mut Writer) {
        w.field_u64("event_id", self.event_id)
            .field_str("conversation", &self.conversation)
            .field_u64("seq", self.seq)
            .field_str("from", &self.from)
            .field_str("to", &self.to.to_wire())
            .field_str("client_id", &self.client_id)
            .key("envelope");
        write_envelope(w, &self.envelope);
        w.field_u64("timestamp_s", self.timestamp_s);
    }

    pub fn from_value(v: &Value) -> Result<Self, Error> {
        if v.get("text").is_some() {
            return Err(Error::InvalidField("text"));
        }
        let to = Target::parse(req_str(v, "to")?)?;
        let msg = Self {
            event_id: req_u64(v, "event_id")?,
            conversation: String::from(req_str(v, "conversation")?),
            seq: req_u64(v, "seq")?,
            from: String::from(req_str(v, "from")?),
            envelope: decode_envelope(req_obj(v, "envelope")?, &to)?,
            to,
            client_id: String::from(req_str(v, "client_id")?),
            timestamp_s: req_u64(v, "timestamp_s")?,
        };
        msg.validate()?;
        Ok(msg)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkUpdate {
    pub event_id: u64,
    pub conversation: String,
    pub by: String,
    pub kind: MarkKind,
    pub up_to_seq: u64,
    pub timestamp_s: u64,
}

impl MarkUpdate {
    pub fn validate(&self) -> Result<(), Error> {
        if self.event_id == 0 {
            return Err(Error::InvalidField("event_id"));
        }
        validate_conversation_id(&self.conversation)?;
        validate_account_name(&self.by)?;
        if self.up_to_seq == 0 {
            return Err(Error::InvalidField("up_to_seq"));
        }
        Ok(())
    }

    pub fn write_fields(&self, w: &mut Writer) {
        w.field_u64("event_id", self.event_id)
            .field_str("conversation", &self.conversation)
            .field_str("by", &self.by)
            .field_str("kind", self.kind.as_str())
            .field_u64("up_to_seq", self.up_to_seq)
            .field_u64("timestamp_s", self.timestamp_s);
    }

    pub fn from_value(v: &Value) -> Result<Self, Error> {
        let mark = Self {
            event_id: req_u64(v, "event_id")?,
            conversation: String::from(req_str(v, "conversation")?),
            by: String::from(req_str(v, "by")?),
            kind: MarkKind::parse(req_str(v, "kind")?)?,
            up_to_seq: req_u64(v, "up_to_seq")?,
            timestamp_s: req_u64(v, "timestamp_s")?,
        };
        mark.validate()?;
        Ok(mark)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventItem {
    Message(StoredMessage),
    Mark(MarkUpdate),
}

impl EventItem {
    pub fn event_id(&self) -> u64 {
        match self {
            EventItem::Message(m) => m.event_id,
            EventItem::Mark(m) => m.event_id,
        }
    }

    pub fn kind_str(&self) -> &'static str {
        match self {
            EventItem::Message(_) => "message",
            EventItem::Mark(_) => "mark",
        }
    }

    pub fn validate(&self) -> Result<(), Error> {
        match self {
            EventItem::Message(m) => m.validate(),
            EventItem::Mark(m) => m.validate(),
        }
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        self.write_into(&mut w);
        w.finish()
    }

    pub fn write_into(&self, w: &mut Writer) {
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("type", self.kind_str());
        match self {
            EventItem::Message(m) => m.write_fields(w),
            EventItem::Mark(m) => m.write_fields(w),
        }
        w.end_object();
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        match req_str(v, "type")? {
            "message" => Ok(EventItem::Message(StoredMessage::from_value(v)?)),
            "mark" => Ok(EventItem::Mark(MarkUpdate::from_value(v)?)),
            _ => Err(Error::InvalidField("type")),
        }
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

/// Encodes one Server-Sent Event frame (`id`, `event`, `data` and blank terminating line).
pub fn encode_sse_event(item: &EventItem) -> String {
    format!(
        "id: {}\nevent: {}\ndata: {}\n\n",
        item.event_id(),
        item.kind_str(),
        item.encode()
    )
}

/// Validates a decoded SSE event whose `data` JSON was already turned into `Value`.
pub fn decode_sse_value(event_kind: &str, id: &str, data: &Value) -> Result<EventItem, Error> {
    let item = EventItem::decode_value(data)?;
    if !event_kind.is_empty() && event_kind != item.kind_str() {
        return Err(Error::InvalidSse);
    }
    if !id.is_empty() {
        let parsed_id: u64 = id.parse().map_err(|_| Error::InvalidSse)?;
        if parsed_id != item.event_id() {
            return Err(Error::InvalidSse);
        }
    }
    Ok(item)
}

/// Parses one complete SSE frame; returns `Ok(None)` for comment-only keepalives.
pub fn decode_sse_frame(frame: &str) -> Result<Option<EventItem>, Error> {
    if frame.len() > SSE_EVENT_MAX {
        return Err(Error::InvalidSse);
    }
    let mut kind = "";
    let mut id = "";
    let mut data = String::new();
    let mut has_data = false;
    for raw in frame.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.is_empty() || line.starts_with(':') {
            continue;
        }
        let (field, val) = match line.split_once(':') {
            Some((k, v)) => (k, v.strip_prefix(' ').unwrap_or(v)),
            None => return Err(Error::InvalidSse),
        };
        match field {
            "event" => kind = val,
            "id" => {
                if val.contains('\0') {
                    return Err(Error::InvalidSse);
                }
                id = val;
            }
            "data" => {
                if has_data {
                    data.push('\n');
                }
                data.push_str(val);
                has_data = true;
            }
            "retry" => {}
            _ => return Err(Error::InvalidSse),
        }
    }
    if !has_data {
        if kind.is_empty() && id.is_empty() {
            return Ok(None);
        }
        return Err(Error::InvalidSse);
    }
    let value = json::parse(&data)?;
    decode_sse_value(kind, id, &value).map(Some)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventsBatch {
    pub events: Vec<EventItem>,
    pub last_event_id: u64,
}

impl EventsBatch {
    pub fn validate(&self) -> Result<(), Error> {
        if self.events.len() > EVENTS_BATCH_MAX {
            return Err(Error::InvalidField("events"));
        }
        let mut prev = 0u64;
        for ev in &self.events {
            ev.validate()?;
            if ev.event_id() <= prev {
                return Err(Error::InvalidField("events"));
            }
            prev = ev.event_id();
        }
        if prev > self.last_event_id {
            return Err(Error::InvalidField("last_event_id"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .key("events")
            .begin_array();
        for ev in &self.events {
            ev.write_into(&mut w);
        }
        w.end_array()
            .field_u64("last_event_id", self.last_event_id)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let arr = req_array(v, "events")?;
        if arr.len() > EVENTS_BATCH_MAX {
            return Err(Error::InvalidField("events"));
        }
        let mut events = Vec::with_capacity(arr.len());
        for item in arr {
            events.push(EventItem::decode_value(item)?);
        }
        let last_event_id = req_u64(v, "last_event_id")?;
        let batch = Self {
            events,
            last_event_id,
        };
        batch.validate()?;
        Ok(batch)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkRequest {
    pub peer: Target,
    pub kind: MarkKind,
    pub up_to_seq: u64,
}

impl MarkRequest {
    pub fn validate(&self) -> Result<(), Error> {
        match &self.peer {
            Target::Account(a) => validate_account_name(a)?,
            Target::Room(r) => validate_room_name(r)?,
        }
        if self.up_to_seq == 0 {
            return Err(Error::InvalidField("up_to_seq"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("peer", &self.peer.to_wire())
            .field_str("kind", self.kind.as_str())
            .field_u64("up_to_seq", self.up_to_seq)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let req = Self {
            peer: Target::parse(req_str(v, "peer")?)?,
            kind: MarkKind::parse(req_str(v, "kind")?)?,
            up_to_seq: req_u64(v, "up_to_seq")?,
        };
        req.validate()?;
        Ok(req)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkResponse {
    pub conversation: String,
    pub kind: MarkKind,
    pub up_to_seq: u64,
    pub event_id: u64,
}

impl MarkResponse {
    pub fn validate(&self) -> Result<(), Error> {
        validate_conversation_id(&self.conversation)?;
        if self.up_to_seq == 0 {
            return Err(Error::InvalidField("up_to_seq"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("conversation", &self.conversation)
            .field_str("kind", self.kind.as_str())
            .field_u64("up_to_seq", self.up_to_seq)
            .field_u64("event_id", self.event_id)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let resp = Self {
            conversation: String::from(req_str(v, "conversation")?),
            kind: MarkKind::parse(req_str(v, "kind")?)?,
            up_to_seq: req_u64(v, "up_to_seq")?,
            event_id: req_u64(v, "event_id")?,
        };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberWatermark {
    pub account: String,
    pub delivered_seq: u64,
    pub read_seq: u64,
}

impl MemberWatermark {
    pub fn validate(&self) -> Result<(), Error> {
        validate_account_name(&self.account)?;
        if self.read_seq > self.delivered_seq {
            return Err(Error::InvalidField("read_seq"));
        }
        Ok(())
    }
}

/// History page for one conversation, strictly ordered by ascending server conversation `seq`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryResponse {
    pub conversation: String,
    pub messages: Vec<StoredMessage>,
    pub marks: Vec<MemberWatermark>,
    pub has_more: bool,
}

impl HistoryResponse {
    pub fn validate(&self) -> Result<(), Error> {
        validate_conversation_id(&self.conversation)?;
        if self.messages.len() > HISTORY_PAGE_MAX {
            return Err(Error::InvalidField("messages"));
        }
        let mut prev_seq = 0u64;
        for m in &self.messages {
            m.validate()?;
            if m.conversation != self.conversation || m.seq <= prev_seq {
                return Err(Error::InvalidField("messages"));
            }
            prev_seq = m.seq;
        }
        if self.marks.len() > ROOM_MEMBERS_MAX {
            return Err(Error::InvalidField("marks"));
        }
        for wm in &self.marks {
            wm.validate()?;
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("conversation", &self.conversation)
            .key("messages")
            .begin_array();
        for m in &self.messages {
            w.begin_object();
            m.write_fields(&mut w);
            w.end_object();
        }
        w.end_array().key("marks").begin_array();
        for wm in &self.marks {
            w.begin_object()
                .field_str("account", &wm.account)
                .field_u64("delivered_seq", wm.delivered_seq)
                .field_u64("read_seq", wm.read_seq)
                .end_object();
        }
        w.end_array()
            .field_bool("has_more", self.has_more)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let conversation = String::from(req_str(v, "conversation")?);
        let msg_arr = req_array(v, "messages")?;
        if msg_arr.len() > HISTORY_PAGE_MAX {
            return Err(Error::InvalidField("messages"));
        }
        let mut messages = Vec::with_capacity(msg_arr.len());
        for item in msg_arr {
            messages.push(StoredMessage::from_value(item)?);
        }
        let marks_arr = req_array(v, "marks")?;
        if marks_arr.len() > ROOM_MEMBERS_MAX {
            return Err(Error::InvalidField("marks"));
        }
        let mut marks = Vec::with_capacity(marks_arr.len());
        for item in marks_arr {
            marks.push(MemberWatermark {
                account: String::from(req_str(item, "account")?),
                delivered_seq: req_u64(item, "delivered_seq")?,
                read_seq: req_u64(item, "read_seq")?,
            });
        }
        let has_more = req_bool(v, "has_more")?;
        let resp = Self {
            conversation,
            messages,
            marks,
            has_more,
        };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- /mmp/2/contacts ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactAddRequest {
    pub contact: String,
}

impl ContactAddRequest {
    pub fn validate(&self) -> Result<(), Error> {
        validate_account_name(&self.contact)
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("contact", &self.contact)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let req = Self {
            contact: String::from(req_str(v, "contact")?),
        };
        req.validate()?;
        Ok(req)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactEntry {
    pub bundle: PublicBundle,
}

impl ContactEntry {
    pub fn validate(&self) -> Result<(), Error> {
        self.bundle.verify()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactsResponse {
    pub contacts: Vec<ContactEntry>,
}

impl ContactsResponse {
    pub fn validate(&self) -> Result<(), Error> {
        if self.contacts.len() > CONTACTS_MAX {
            return Err(Error::InvalidField("contacts"));
        }
        for c in &self.contacts {
            c.validate()?;
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .key("contacts")
            .begin_array();
        for c in &self.contacts {
            w.begin_object();
            write_public_bundle_fields(&mut w, &c.bundle);
            w.end_object();
        }
        w.end_array().end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let arr = req_array(v, "contacts")?;
        if arr.len() > CONTACTS_MAX {
            return Err(Error::InvalidField("contacts"));
        }
        let mut contacts = Vec::with_capacity(arr.len());
        for item in arr {
            contacts.push(ContactEntry {
                bundle: decode_public_bundle_fields(item)?,
            });
        }
        let resp = Self { contacts };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- /mmp/2/rooms (up to 32 members + signed member key bundles & membership updates) ---

pub fn validate_members(members: &[String]) -> Result<(), Error> {
    if members.is_empty() {
        return Err(Error::EmptyRoomMembers);
    }
    if members.len() > ROOM_MEMBERS_MAX {
        return Err(Error::TooManyRoomMembers(members.len()));
    }
    for (i, m) in members.iter().enumerate() {
        validate_account_name(m)?;
        if members[..i].iter().any(|earlier| earlier == m) {
            return Err(Error::DuplicateRoomMember);
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomCreateRequest {
    pub room: String,
    pub members: Vec<String>,
}

impl RoomCreateRequest {
    pub fn validate(&self) -> Result<(), Error> {
        validate_room_name(&self.room)?;
        validate_members(&self.members)
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("room", &self.room)
            .key("members")
            .begin_array();
        for m in &self.members {
            w.string(m);
        }
        w.end_array().end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let room = String::from(req_str(v, "room")?);
        let arr = req_array(v, "members")?;
        if arr.len() > ROOM_MEMBERS_MAX {
            return Err(Error::TooManyRoomMembers(arr.len()));
        }
        let mut members = Vec::with_capacity(arr.len());
        for item in arr {
            members.push(String::from(item.as_str().ok_or(Error::InvalidField("members"))?));
        }
        let req = Self { room, members };
        req.validate()?;
        Ok(req)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomInfo {
    pub room: String,
    pub creator: String,
    pub members: Vec<String>,
    pub member_bundles: Vec<PublicBundle>,
}

impl RoomInfo {
    pub fn validate(&self) -> Result<(), Error> {
        validate_room_name(&self.room)?;
        validate_account_name(&self.creator)?;
        validate_members(&self.members)?;
        if !self.members.iter().any(|m| m == &self.creator) {
            return Err(Error::InvalidField("creator"));
        }
        if self.member_bundles.len() > ROOM_MEMBERS_MAX {
            return Err(Error::TooManyRoomMembers(self.member_bundles.len()));
        }
        for b in &self.member_bundles {
            b.verify()?;
            if !self.members.iter().any(|m| m == &b.account) {
                return Err(Error::InvalidField("member_bundles"));
            }
        }
        Ok(())
    }

    pub fn write_item_fields(&self, w: &mut Writer) {
        w.field_str("room", &self.room)
            .field_str("creator", &self.creator)
            .key("members")
            .begin_array();
        for m in &self.members {
            w.string(m);
        }
        w.end_array().key("member_bundles").begin_array();
        for b in &self.member_bundles {
            w.begin_object();
            write_public_bundle_fields(w, b);
            w.end_object();
        }
        w.end_array();
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object().field_str("version", VERSION);
        self.write_item_fields(&mut w);
        w.end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        Self::from_item_value(v)
    }

    pub fn from_item_value(v: &Value) -> Result<Self, Error> {
        let room = String::from(req_str(v, "room")?);
        let creator = String::from(req_str(v, "creator")?);
        let arr = req_array(v, "members")?;
        if arr.len() > ROOM_MEMBERS_MAX {
            return Err(Error::TooManyRoomMembers(arr.len()));
        }
        let mut members = Vec::with_capacity(arr.len());
        for item in arr {
            members.push(String::from(item.as_str().ok_or(Error::InvalidField("members"))?));
        }
        let mut member_bundles = Vec::new();
        if let Some(mb_val) = v.get("member_bundles") {
            let mb_arr = mb_val.as_array().ok_or(Error::InvalidField("member_bundles"))?;
            if mb_arr.len() > ROOM_MEMBERS_MAX {
                return Err(Error::TooManyRoomMembers(mb_arr.len()));
            }
            for item in mb_arr {
                member_bundles.push(decode_public_bundle_fields(item)?);
            }
        }
        let info = Self {
            room,
            creator,
            members,
            member_bundles,
        };
        info.validate()?;
        Ok(info)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomsResponse {
    pub rooms: Vec<RoomInfo>,
}

impl RoomsResponse {
    pub fn validate(&self) -> Result<(), Error> {
        if self.rooms.len() > CONTACTS_MAX {
            return Err(Error::InvalidField("rooms"));
        }
        for r in &self.rooms {
            r.validate()?;
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .key("rooms")
            .begin_array();
        for r in &self.rooms {
            w.begin_object();
            r.write_item_fields(&mut w);
            w.end_object();
        }
        w.end_array().end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let arr = req_array(v, "rooms")?;
        if arr.len() > CONTACTS_MAX {
            return Err(Error::InvalidField("rooms"));
        }
        let mut rooms = Vec::with_capacity(arr.len());
        for item in arr {
            rooms.push(RoomInfo::from_item_value(item)?);
        }
        let resp = Self { rooms };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- Structured server refusal / error response ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorResponse {
    pub error: String,
    pub detail: String,
    pub retry_after_s: Option<u64>,
}

impl ErrorResponse {
    pub fn validate(&self) -> Result<(), Error> {
        if self.error.is_empty()
            || self.error.len() > 64
            || !self
                .error
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(Error::InvalidField("error"));
        }
        if self.detail.is_empty() || self.detail.len() > 512 {
            return Err(Error::InvalidField("detail"));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("error", &self.error)
            .field_str("detail", &self.detail);
        if let Some(sec) = self.retry_after_s {
            w.field_u64("retry_after_s", sec);
        }
        w.end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let error = String::from(req_str(v, "error")?);
        let detail = String::from(req_str(v, "detail")?);
        let retry_after_s = match v.get("retry_after_s") {
            None | Some(Value::Null) => None,
            Some(val) => Some(val.as_u64().ok_or(Error::InvalidField("retry_after_s"))?),
        };
        let resp = Self {
            error,
            detail,
            retry_after_s,
        };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}

// --- /mmp/2/blobs/<sha256_hex> (`950-COM-0016`) ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlobPutResponse {
    pub blob_sha256: [u8; 32],
    pub size: u64,
    pub duplicate: bool,
}

impl BlobPutResponse {
    pub fn validate(&self) -> Result<(), Error> {
        let min = crate::MIN_FILE_CIPHER_BYTES as u64;
        let max = crate::MAX_FILE_CIPHER_BYTES as u64;
        if self.size < min || self.size > max {
            return Err(Error::FileTooLarge(
                (self.size as usize).saturating_sub(crate::e2ee::AEAD_TAG_LEN),
            ));
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut w = Writer::new();
        w.begin_object()
            .field_str("version", VERSION)
            .field_str("blob_sha256", &hex(&self.blob_sha256))
            .field_u64("size", self.size)
            .field_bool("duplicate", self.duplicate)
            .end_object();
        w.finish()
    }

    pub fn decode_value(v: &Value) -> Result<Self, Error> {
        check_object_version(v)?;
        let blob_sha256 =
            parse_hex32(req_str(v, "blob_sha256")?).ok_or(Error::InvalidHex("blob_sha256"))?;
        let size = req_u64(v, "size")?;
        let duplicate = req_bool(v, "duplicate")?;
        let resp = Self {
            blob_sha256,
            size,
            duplicate,
        };
        resp.validate()?;
        Ok(resp)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        Self::decode_value(&json::parse(text)?)
    }
}
