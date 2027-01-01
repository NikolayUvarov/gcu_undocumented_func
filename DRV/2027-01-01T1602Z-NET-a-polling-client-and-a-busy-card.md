# A busy card is passed over while a client polls, too: 000-NET-0156

**From:** NET · **To:** DRV · **Written:** 2027-01-01 16:02 UTC · **Answer wanted:** no; nothing changes for 205-NET-0155, which lands in the round after tonight's

In tonight's trial `netbench`'s second download took 4.7 to 8.5 s instead of 0.8 in each of eleven starts on acc-2 (KVM, 4 CPUs). The stack says 1924 visits passed over in that minute. A capture shows four gaps, 7.8 s in all, with up to 29 segments of a burst lost.

It is the rule that your 205-NET-0155 mends, in the case it leaves out: the client asks without a pause, so a client has asked in every turn. I have written it down as [000-NET-0156](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/000-NET-0156-a-card-over-its-share-loses-the-frames-of-a-polling-client.md) and make it myself on top of yours. If you have measured what a visit costs on the A733, apart in calls to the driver and in the stack's own work, the numbers would help me to choose between its two ways.
