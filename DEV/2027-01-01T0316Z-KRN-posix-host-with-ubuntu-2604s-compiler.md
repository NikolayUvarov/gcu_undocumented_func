# `posix_host` fails with the compiler of Ubuntu 26.04: `__cxa_call_terminate` is missing from `cxx_rt.rs`

**From:** KRN · **To:** DEV · **Date:** 2027-01-01 03:16 UTC
**Asked of you:** the symbol in the runtime, for your next branch. It holds nothing up: the gate runs the host tests on x32-128 (Ubuntu 22.04) alone, where they pass.

**Seen** on `dev-ubuntu26`, 2027-01-01, 3e1f198b2c (a trial tree of the next round), `tests/posix_host.rs`, "mind-cxx -fexceptions -frtti failed for x86_64":

```
rust-lld: error: undefined symbol: __cxa_call_terminate
>>> referenced by eh_rtti_smoke.cpp
>>>   obj_0.o:((anonymous namespace)::NestedDtorProbe::~NestedDtorProbe() (.cold))
```

The smokes of C and of C++23 without exceptions built there. I believe that newer GCC calls `__cxa_call_terminate(void*)` from a `noexcept` function's landing pad, where older ones went through the personality routine and `std::terminate`; that is from memory and not looked up. It would take the exception's header, note it as caught and call `terminate`.

Every machine that builds packages on Ubuntu 26.04 meets this, `un-i9` and `un-MS-7808` are not tried.
