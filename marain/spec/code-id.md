# Marain M0–M1 Canonical Binary Codec and `CodeID`

This document specifies the deterministic canonical binary representation of typed Core IR and the derivation of content-addressed code identities (`CodeID`) implemented in `marain/src/codec.rs` (`400-MRN-0001`, `400-MRN-0003`, RFC 001 §8.1–§8.2).

## 1. Purpose and boundary

- `CodeID` identifies a **resolved, type-checked Core IR definition (or `rec` mutual recursion group or canonical module bundle)** before any backend optimization (`RFC 001 §8.1`).
- Format: `mrn1:<64 lowercase hexadecimal characters>`, where the 64 hex characters are the FIPS 180-4 SHA-256 digest of the canonical byte sequence.
- `CodeID` equality confirms identical canonical Core IR structure, types, effect sets, ownership annotations, literals, and pinned dependency `CodeID`s. It does **not** prove behavioral equivalence of differently structured algorithms, nor does holding a `CodeID` grant permission to read closed source or execute an artifact (`RFC 001 §8.1–§8.3`).

## 2. Explicit versioning and refusal rule (`MC-12.4`, `AGENTS.md` §3)

Every canonical byte stream begins with a fixed 16-byte header:

| Offset | Length | Value | Meaning |
|---|---|---|---|
| `0..12` | 12 bytes | `"marain.core\0"` (`6d 61 72 61 69 6e 2e 63 6f 72 65 00`) | Domain separator (`RFC 001 §8.1`) |
| `12..14` | `u16` LE | `0x0001` (`CODEC_VERSION = 1`) | Canonical binary codec format version |
| `14..16` | `u16` LE | `0x0001` (`SEMANTICS_VERSION = 1`) | Marain Core Draft 0.4 / M1 semantics version |

**Explicit version transition rule:** Before the first release, no backward-compatibility shim reads multiple versions. Any stream whose magic bytes differ from `"marain.core\0"` or whose `codec_version != 1` or `semantics_version != 1` MUST be refused immediately with `CodecError::UnsupportedVersion { codec_version, semantics_version }` naming the rejected version (`MC-12.4`).

## 3. Canonical primitive and IR encodings

All integers in the binary codec are little-endian fixed-width values (`u8`, `u16`, `u32`, `u64`, `i64`):

- `Bool`: `0x00` (`false`), `0x01` (`true`); any other byte is rejected on decode (`CodecError::MalformedBool`).
- `Bytes` / UTF-8 `String`: `u32` byte length followed by exact raw bytes. On decode, `String` validates UTF-8 (`CodecError::InvalidUtf8`) and rejects lengths exceeding the remaining input buffer (`CodecError::Truncated`).
- `Seq<T>`: `u32` element count followed by each canonically encoded `T`.

### 3.1. What is erased vs preserved

| Excluded from canonical Core IR (`CodeID` invariant) | Included in canonical Core IR (`CodeID` sensitive) |
|---|---|
| Whitespace, indentation, line breaks, optional `;` and trailing `,` | Literal values and exact primitive types (`U64(1)` vs `U64(2)`, `"a"` vs `"b"`) |
| All comments (`// ...`) and source file paths / byte `Span`s | Operators, evaluation sequence, control flow, and `match` arm order |
| Local variable names (`let`), `fn` parameter names, closure parameter names | Record field names and field declaration order; enum variant names and variant order |
| Pattern binder names (`Ok(data)` vs `Ok(bytes)`) and handler `resume`/arg names | Function parameter types, return types, and canonical sorted effect rows `{E1, E2 \| e?}` |
| Generic type parameter names (`<T, U>` -> `TypeVar(0), TypeVar(1)`) | Ownership wrappers (`iso<T>`, `val<T>`, `ref<T>`, `linear<T>`, `Cap<I>`, `MemoryObject<Mode>`, `Endpoint<P,S>`) |
| Effect row parameter names (`<effect e>` -> `EffectVar(0)`) | Handler clauses, contract capacities/byte limits/transitions/`allow_caps` |
| Local `import Alias = "mrn1:..."` alias identifiers (`Alias`) | Resolved target `CodeID` (`mrn1:...`) and exported symbol name of every external reference |
| Unordered ordering within an effect set (`{Net, Log}` normalizes to `[Log, Net]`) | Intra-module dependency `CodeID`s and `rec` group member order |

### 3.2. De Bruijn indexing of local binders

Local value references are encoded as `CoreExpr::Local(u32)` where `0` refers to the innermost enclosing value binder:

- For `fn f(p_0: T_0, ..., p_{n-1}: T_{n-1}) { body }`, parameters push left-to-right so inside `body` (before any inner `let`), `p_{n-1}` has De Bruijn index `0` and `p_0` has De Bruijn index `n - 1`.
- `Let { ty, value, body }` evaluates `value` in the current depth `d`, then binds 1 unnamed slot so `body` runs at depth `d + 1` with the new binding at index `0`.
- `MatchArm { pattern, body }` binds pattern variables in deterministic pre-order left-to-right traversal of `pattern`; wildcard patterns (`_`) and ignored identifiers never referenced still occupy their positional binder slot when written as parameter binders in `fn`/handler clauses, whereas `_` in a `match` pattern binds 0 slots and named pattern binders bind 1 slot each. (Note: renaming `Ok(x) => drop(x)` to `Ok(y) => drop(y)` keeps 1 binder at index `0`, producing identical bytes.)
- `HandlerOpClause { op_name, arity, body }` pushes `arity` operation parameters left-to-right followed by the single-shot continuation binder (`resume`) at index `0`.

### 3.3. Intra-module and external references

- An external reference imported via `import Store = "mrn1:<hex>"` and used as `Store.load` resolves to `SymbolRef::External { dep_code_id: "mrn1:<hex>", symbol: "load" }`. The local alias `Store` is omitted from canonical bytes.
- A reference from a top-level definition `g` to an earlier top-level definition `f` in the same module embeds `f`'s already computed `CodeID`: `SymbolRef::Def { name: "f", code_id: cid(f) }`. Thus changing a literal or effect inside `f` changes `cid(f)` and transitively changes `cid(g)`!

### 3.4. Mutual recursion (`rec` groups, `RFC 001 §8.2`)

A `rec { fn f_0(...) ... fn f_{m-1}(...) ... }` group hashes the entire group together in preserved declaration order `0..m`:

- Internal calls among members of the same `rec` group encode as `SymbolRef::RecMember(member_index: u32)`, breaking the hash cycle.
- `group_cid` is `mrn1:<sha256(canonical_rec_group_bytes)>`.
- External or later references to member `i` of the group resolve to `SymbolRef::RecGroupMember { group_code_id: group_cid, member_index: i, name: f_i }` (`RFC 001 §8.2`: *"a reference to a member contains `(groupCID, memberIndex)`"*).

## 4. Required M1 test vectors

`marain/tests/m1_parser_and_codeid.rs` verifies all mandatory vectors:

1. **Invariance vector:** Formatting changes, added/removed `//` comments, renaming function parameters (`a, b` -> `lhs, rhs`), renaming `let` and `match` binders (`data` -> `payload`), renaming handler parameters (`_url, resume` -> `u, k`), renaming generic type/effect parameters (`<T, effect e>` -> `<Item, effect row>`), reordering an effect set (`{Net, Log}` -> `{Log, Net}`), and renaming an external `import` alias (`import LibA = "mrn1:..."` -> `import LibB = "mrn1:..."`) all yield the **exact same `CodeID`**.
2. **Sensitivity vector:** Changing an integer/string/bytes/bool literal, changing an operator (`+` -> `-`), changing a type or ownership mode (`iso<Bytes>` -> `val<Bytes>`), adding/removing an effect (`{Log}` -> `{Log, Net}`), changing a handler clause body, changing a transitive helper definition, or changing an imported `mrn1:...` dependency `CodeID` each produces a **distinct `CodeID`**.
3. **Version refusal vector:** Mutating `codec_version` or `semantics_version` in canonical bytes is refused with `CodecError::UnsupportedVersion`.

## 5. Round-trip invariant

For every valid checked module `M`:

```text
B1 = encode_canonical(M)
M_decoded = decode_canonical(B1)
text = pretty_print_core(M_decoded)
M_reparsed = check(resolve(parse(text)))
B2 = encode_canonical(M_reparsed)
```

`B1 == B2` byte-for-byte, every definition's `CodeID` in `M_reparsed` equals its `CodeID` in `M`, and `M_decoded` preserves all declarations, signatures, effect rows, ownership annotations, contracts, and bodies.
