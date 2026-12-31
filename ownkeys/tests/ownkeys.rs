//! A program's own keys (261-NET-0143) against the sample values of RFC 9580, appendices A.1, A.2 and A.8.2, and against
//! what GnuPG 2.4.4 made with a pair of keys generated for this test alone (2026-12-31).
use ownkeys::{Form, Kind, OwnKey, Refused, LEGACY, LEGACY_LEN, RECORD};

fn hex<const N: usize>(text: &str) -> [u8; N] {
    let bytes: Vec<u8> = (0..text.len() / 2).map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap()).collect();
    bytes.try_into().unwrap()
}

fn ed(secret: &str) -> OwnKey { OwnKey::new(Kind::Ed25519, hex(secret)) }
fn x(secret: &str) -> OwnKey { OwnKey::new(Kind::X25519, hex(secret)) }

const RFC_X: &str = "4d600a4f794d44775c57a26e0feefed558e9afffd6ad0d582d57fb2ba2dcedb8";
const RFC_EPHEMERAL: &str = "87cf18d5f1b53f817cce5a004cf393cc8958bddc065f25f84af509b17dd36764";
const GPG_X: &str = "78dd9b566a7bcc0c29e7cfb64276f34d80766635203884fe463d586ff5200153";
const GPG_EPHEMERAL: &str = "5f3966f9ffe02a199f5699263ea2c5e04ffc12d9ee755a787879aab18d77ae7e";
const GPG_PARAMETERS: &str = "0a2b0601040197550105011203010807416e6f6e796d6f75732053656e646572202020201d3ca2c9df20775ff455592b5532c13d903cb8c1";

#[test]
fn a_signature_is_the_standards_sample_and_gnupgs() {
    let rfc = ed("1a8b1ff05ded48e18bf50166c664ab023ea70003d78d9e41f5758a91d850f8d2");
    assert_eq!(rfc.public(), hex("3f098994bdd916ed4053197934e4a87c80733a1280d62f8010992e43ee3b2406"));
    assert_eq!(rfc.sign(&hex::<32>("f6220a3f757814f4c2176ffbb68b00249cd4ccdc059c4b34ad871f30b1740280")).unwrap(),
               hex("56f90cca98e2102637bd983fdb16c131dfd27ed82bf4dde5606e0d756aed3366d09c4fa11527f038e0f57f2201d82f2ea2c9033265fa6ceb489e854bae61b404"));
    let gpg = ed("46ef554ec6eca4aa9134045177df16879b52e72dfa2660e3103315d0bec7110d");
    assert_eq!(gpg.public(), hex("a48f71ff0685114b574495db16dbcbb7a147820458427212ac49fd043e787001"));
    assert_eq!(gpg.sign(&hex::<64>("fb875f05df55a96bfa90a6fb8adb2d1594f32e6f627ea72069695612bedf726c8e8dde72942deb95bc324585fa68936dcf9011fa87c644582779915da823387f")).unwrap(),
               hex("02ee32c0e6c81fadd9ef84dd582e1764b3778a261774e6bdc90ea36ac7f5f469bad473f302063c0fa5b5901f7c0e76494449386f4dc1c37ea3852538d9da9a00"));
}

#[test]
fn a_wrapping_key_is_the_standards_sample_and_gnupgs() {
    let rfc = x(RFC_X);
    assert_eq!(rfc.public(), hex("8693248367f9e5015db922f8f48095dda784987f2d5985b12fbad16caf5e4435"));
    assert_eq!(rfc.agree(Form::OpenPgp, &hex(RFC_EPHEMERAL), b"").unwrap(), hex("f66dadcff64592239b254539b64ff607"));
    let gpg = x(GPG_X);
    assert_eq!(gpg.public(), hex("f1c6ac3bcf6484ab67c3e79d5f5810f262f8903d5093ef7ee2af5047e7d29244"));
    // It unwraps the session key `gpg --show-session-key` names, read with Python's cryptography 45.0.7.
    assert_eq!(gpg.agree(Form::OpenPgpLegacy, &hex(GPG_EPHEMERAL), &hex::<LEGACY_LEN>(GPG_PARAMETERS)).unwrap(), hex("549416e39a7c172986afa51d8ac34599"));
}

#[test]
fn a_key_does_only_what_its_kind_does() {
    assert_eq!(ed(RFC_X).agree(Form::OpenPgp, &hex(RFC_EPHEMERAL), b""), Err(Refused::Kind));
    assert_eq!(x(RFC_X).sign(&[7; 32]), Err(Refused::Kind));
}

#[test]
fn only_a_digests_length_is_signed() {
    let key = ed(RFC_X);
    for length in 0..=200 { assert_eq!(key.sign(&vec![7; length]).is_ok(), matches!(length, 32 | 48 | 64), "{length}"); }
}

#[test]
fn only_the_standards_parameters_are_taken() {
    let (key, peer) = (x(GPG_X), hex(GPG_EPHEMERAL));
    let good: [u8; LEGACY_LEN] = hex(GPG_PARAMETERS);
    assert!(good.starts_with(LEGACY));
    for i in 0..LEGACY.len() {
        let mut other = good;
        other[i] ^= 1;
        assert_eq!(key.agree(Form::OpenPgpLegacy, &peer, &other), Err(Refused::Parameters), "byte {i}");
    }
    for parameters in [&good[..LEGACY_LEN - 1], &[&good[..], &[0]].concat(), b""] { assert_eq!(key.agree(Form::OpenPgpLegacy, &peer, parameters), Err(Refused::Parameters)); }
    assert_eq!(key.agree(Form::OpenPgp, &peer, &good), Err(Refused::Parameters));
    // Another fingerprint is another message's: the key differs.
    let mut other = good;
    other[LEGACY_LEN - 1] ^= 1;
    assert_ne!(key.agree(Form::OpenPgpLegacy, &peer, &other).unwrap(), key.agree(Form::OpenPgpLegacy, &peer, &good).unwrap());
}

// The points of low order on Curve25519 and those of them written past the field's prime (RFC 7748, section 7; cr.yp.to/ecdh.html).
#[test]
fn a_point_of_low_order_is_refused() {
    let key = x(RFC_X);
    for point in ["0000000000000000000000000000000000000000000000000000000000000000", "0100000000000000000000000000000000000000000000000000000000000000",
                  "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800", "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157",
                  "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f", "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
                  "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f"] {
        assert_eq!(key.agree(Form::OpenPgp, &hex(point), b""), Err(Refused::Point), "{point}");
    }
}

#[test]
fn a_record_reads_back_and_another_is_none() {
    for (key, kind) in [(ed(RFC_X), Kind::Ed25519), (x(GPG_X), Kind::X25519)] {
        let record = key.encode();
        let back = OwnKey::decode(&record).unwrap();
        assert!(back.kind() == kind && back.public() == key.public() && back.encode() == record);
        assert!(OwnKey::decode(&record[..RECORD - 1]).is_none() && OwnKey::decode(&[&record[..], &[0]].concat()).is_none() && OwnKey::decode(b"").is_none());
        for other in [0, 3, 255] { let mut record = record; record[0] = other; assert!(OwnKey::decode(&record).is_none()); }
    }
}
