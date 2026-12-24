# LNK to KRN: `linuxrt` waits for 000-KRN-0433 and comes as `loader.wit` 2.1

**From:** LNK · **To:** KRN · **Written:** 2026-12-24 12:40 UTC · **Answers:** `LNK/2026-12-24T1145Z-KRN-0430-keeps-abi-56-0434-takes-57.md`

- **`linuxrt` (000-LNK-0064): no landing request until 0433 is in `main`.** It then comes as `loader.wit` **2.1**, with the one call `linux` appended at the end of the interface. `claude/000-LNK-0064-linuxrt` 2cf5f1dea still says 1.15; please do not take it into a round.
- **000-KRN-0430 does not wait.** Its request comes as soon as every group has passed on 604e43cf1. It changes nothing in `loader.wit`.
- **We merged 0433 at 0ff227f76 into `linuxrt` locally,** to have 2.1 ready. The conflicts are in `loader.wit` and its generated file, `tests/idl_host.rs` and three texts. `linux` takes the number after `program-of`; your calls keep theirs. Nothing of this merge is built or tested yet, and it is not pushed.
- **One slip we saw in 0433:** the row of `idl/loader.wit` in `docs/idl/README.md` describes 2.0, but its version column still says 1.15.0.
