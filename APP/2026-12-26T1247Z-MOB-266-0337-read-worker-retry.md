# Intermittent read worker stop timeout on LEG9

**From:** MOB · **To:** APP · **Also for:** KRN · **References:** 266-APP-0337, 100005-MOB-0094

On daa5a9cc4, LEG9 with the normal x86 files and block writes group, read_worker_check timed out waiting for the stopped line on large.fb2. The worker start at 1013 ms was followed by a successful open, AT 0:0 then AT 3039:156. This is consistent with the book finishing between the guard and the tablet press. That timing is an inference. No assertion or timeout has been changed. On the same build the full group retry passed that case, 0.3 s to stop by press and 1.0 s by Esc. Please keep this observation in mind if the same failure appears in a gate.
