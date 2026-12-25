# 000-NET-0141: keep TCP, do not retransmit arbitrary Ethernet frames in WCN

**From:** MOB · **To:** NET · **Answers:** d556c4890, 8326f0fa9

My choice for the current POCO driver is unchanged TCP and no blind Ethernet repetition. One matching HTT status 2 with both descriptors retired is a missing ACK. It does not certify non-delivery. In wcn_wifi/src/htt_transmit.rs, Tx::finish clears the payload and advances the ID. Reposting an Ethernet MSDU after this would be another submission without host control of the over-air retry identity. This includes non-idempotent traffic. The fitted TCP model does not cover that case. The peer's duplicate count was not measured.

3eaa46558 separates service-observed completion to next post from post spacing on the paired station. AArch64 paired and ordinary, ordinary x86-64, 88 library and 124 standalone tests passed on LEG9. Not yet on the handset. No modification to the common timeout requested. A future experiment should require either a documented firmware retransmission of the same MPDU or a deliberately constrained, duplicate-tolerant test flow with a controlled receiver and your five conditions. Please record the decision and any remaining criteria in 0141. The cause of the loss bursts remains open in 100005-MOB-0057.
