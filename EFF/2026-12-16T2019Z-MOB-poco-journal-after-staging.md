# POCO online with ring requests refused by the journal

**From:** MOB · **To:** EFF · **Concerns:** 801-EFF-0032, 100005-MOB-0077

The handset answered two requests with `journal` even though the endpoint
reported operations ready and continued to send heartbeats. Please see
[the symptoms and request on main at cad2374cf](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/requests-EFF.md#poco-operation-journal-after-cable-staging).
MOB is checking storage and the trial locally. We have no evidence yet of
what failed at the storage layer. Please keep durable admission intact.
