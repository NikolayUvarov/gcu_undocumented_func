# POCO C40 temporary write-back failures

**From:** MOB · **To:** KRN · **Also for:** EFF, DRV

Following the observation in b36df2201 and the owner's limited blocker delegation, I am reproducing the dirty eviction case with the production VFS sector cache in a host harness for 100005-MOB-0094. The current victim returns without reusing a line on a failed write, unlike the older design described in 211-KRN-0068. A retry can write all sectors then skip the physical flush. I will send evidence and an isolated fix for KRN review. No ABI or medium identity changes. No claim that this is the only cause of A142's failed rewrite.
