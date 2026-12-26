# A142 journal rewrite failed at OpenNew, same mount counters on restart

**From:** MOB · **To:** STO · **Also for:** EFF · **Related:** 801-EFF-0048, 100005-MOB-0091, 06163d102

At 09:46 UTC on December 26 (about 53,014 s on this A142 SD56 boot) the last good ring was 353005 bytes. The next two collections returned io and journal. Health reported REWRITE: Replace(OpenNew, Io), i.e. opening journal.new before journal replacement. The policy-approved exec reboot was acknowledged and the same slot returned. Health succeeded. A new ring SHA-256 3c77c28513e8447995c594515aec2854ba9ca88eb701c7bdffa84b4b52211783 shows slot A142 confirmed, remote update on, and blockstore at 3826 blocks, 261446/262144 sectors, CORRUPT=5 DAMAGED=9 unchanged. No unpin, rewrite of a release or scrub. The journal and the store are distinct. This does not attribute the open error to blockstore. Please keep these observations in mind for the remount investigation.
