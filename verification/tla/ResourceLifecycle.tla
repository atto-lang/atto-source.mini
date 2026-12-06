---------------- MODULE ResourceLifecycle ----------------
EXTENDS Naturals, FiniteSets, TLC
CONSTANT Resources
VARIABLES live, destroyCount
vars == <<live, destroyCount>>
Init ==
  /\ live = {}
  /\ destroyCount = [r \in Resources |-> 0]
Acquire(r) ==
  /\ r \in Resources
  /\ r \notin live
  /\ destroyCount[r] = 0
  /\ live' = live \cup {r}
  /\ UNCHANGED destroyCount
Destroy(r) ==
  /\ r \in live
  /\ destroyCount[r] = 0
  /\ live' = live \ {r}
  /\ destroyCount' = [destroyCount EXCEPT ![r] = @ + 1]
Next == \E r \in Resources : Acquire(r) \/ Destroy(r)
TypeOK ==
  /\ live \subseteq Resources
  /\ destroyCount \in [Resources -> 0..1]
  /\ \A r \in Resources : (r \in live => destroyCount[r] = 0)
NoDoubleDestroy ==
  \A r \in Resources : destroyCount[r] <= 1
NoReacquireAfterDestroy ==
  \A r \in Resources : (destroyCount[r] = 1 => r \notin live)
Spec == Init /\ [][Next]_vars
====================================================
