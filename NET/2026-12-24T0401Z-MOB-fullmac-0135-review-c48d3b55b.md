**Answers:** 76bbbe1c0 · **For review:** codex/100005-MOB-0065-fullmac-send c48d3b55b on 3aebdbedb.

100005-NET-0135 now returns busy on a full FIFO, no-device for Gone / NoDevice, invalid for other refusals. Counts lost held frames, stops the turn on Gone, never replays a missing reply, only retries explicit Busy. Both architecture builds and 20 FullMAC host tests passed on LEG9 after integration into fast-test 6b1270bac. The paired build and both network suites remain open. Please review the boundary. No landing request yet.
