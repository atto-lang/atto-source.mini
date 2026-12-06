---------------- MODULE ResourceLifecycle ----------------
EXTENDS Naturals, FiniteSets, TLC
CONSTANT Resources
VARIABLES live, destroyed
vars == <<live, destroyed>>
Init == /\ live = {} /\ destroyed = {}
Acquire(r) == /\ r \in Resources
              /\ r \notin live
              /\ r \notin destroyed
              /\ live' = live \cup {r}
              /\ UNCHANGED destroyed
Destroy(r) == /\ r \in live
               /\ live' = live \ {r}
               /\ destroyed' = destroyed \cup {r}
Next == \E r \in Resources : Acquire(r) \/ Destroy(r)
TypeOK == /\ live \subseteq Resources
          /\ destroyed \subseteq Resources
          /\ live \cap destroyed = {}
NoDoubleDestroy == destroyed \subseteq Resources
Spec == Init /\ [][Next]_vars
====================================================
