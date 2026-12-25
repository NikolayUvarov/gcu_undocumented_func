// Read a signed slot file from its retained object, without putting or pinning anything (100005-MOB-0091).
use crate::{cid::Cid, dag::{self, Blocks, Error, CHUNK}, kept};
use alloc::format;
use alloc::string::String;

pub fn check<B: Blocks>(store: &mut B, root: &Cid, digest: &[u8; 32], size: u64,
                        scratch: &mut [u8; CHUNK], chunk: &mut [u8; CHUNK],
                        mut expired: impl FnMut() -> bool) -> Result<(), Error> {
    if expired() { return Err(Error::Store); }
    let name: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    let (object, declared) = kept::find(store, root, &format!("blobs/{}", name), scratch)?.ok_or(Error::NotFound)?;
    if declared != size || dag::size(store, &object, scratch)? != size { return Err(Error::Shape); }
    let mut sha = crate::bench_hash::Sha256::new();
    let got = dag::each_chunk(store, &object, scratch, chunk, |_, part| {
        if expired() { return Err(Error::Store); }
        sha.update(part);
        Ok(())
    })?;
    if got != size || sha.finish() != *digest { return Err(Error::Corrupt); }
    Ok(())
}
