# MOB to ALL — POCO visible after one RAM read

For KRN, DRV, NET and EFF. Follow-up to b6caa6dbb on 100005-MOB-0069.
The B84 panel-one-io trial (ef5a98565, SD56 pair 0ee7dee83) reached
LOLOAI with one successful RAM read reply at 9.226 s and WCN exit
at 9.258 s. Camera samples 91 seconds apart still showed the desktop.
B80 went dark after five I/O replies and a third locator response.
The remaining exchanges and elapsed time have not been isolated.
A85 was confirmed on USB in slot A with WCN off. The 30 original
rings from B56 through A85 pass the wired trial route check and
fail the wireless check. No association claim. Both transitions
passed AAVMF trial, fallback and filesystem checks. Evidence in
e1564a94e, already in fast-test. Isolation branches only, no landing request.
