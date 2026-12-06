---------------- MODULE OwnershipLoans ----------------
EXTENDS Naturals, FiniteSets, TLC
CONSTANT Owners, Loans
ASSUME Owners # {}
ASSUME Loans # {}
VARIABLES state, loanOwner, loanKind, active
vars == <<state, loanOwner, loanKind, active>>
Init ==
  /\ state = [o \in Owners |-> "Uninitialized"]
  /\ loanOwner = [l \in Loans |-> CHOOSE o \in Owners : TRUE]
  /\ loanKind = [l \in Loans |-> "None"]
  /\ active = {}
Create(o) ==
  /\ o \in Owners /\ state[o] = "Uninitialized"
  /\ state' = [state EXCEPT ![o] = "Available"]
  /\ UNCHANGED <<loanOwner, loanKind, active>>
SharedBorrow(l,o) ==
  /\ l \in Loans /\ o \in Owners /\ l \notin active /\ state[o] = "Available"
  /\ ~\E x \in active : loanOwner[x] = o /\ loanKind[x] = "Mutable"
  /\ loanOwner' = [loanOwner EXCEPT ![l] = o]
  /\ loanKind' = [loanKind EXCEPT ![l] = "Shared"]
  /\ active' = active \cup {l}
  /\ UNCHANGED state
MutableBorrow(l,o) ==
  /\ l \in Loans /\ o \in Owners /\ l \notin active /\ state[o] = "Available"
  /\ ~\E x \in active : loanOwner[x] = o
  /\ loanOwner' = [loanOwner EXCEPT ![l] = o]
  /\ loanKind' = [loanKind EXCEPT ![l] = "Mutable"]
  /\ active' = active \cup {l}
  /\ UNCHANGED state
EndBorrow(l) ==
  /\ l \in active /\ active' = active \ {l}
  /\ loanKind' = [loanKind EXCEPT ![l] = "None"]
  /\ UNCHANGED <<state, loanOwner>>
Move(o,t) ==
  /\ o \in Owners /\ t \in Owners /\ o # t
  /\ state[o] = "Available" /\ state[t] = "Uninitialized"
  /\ ~\E x \in active : loanOwner[x] = o
  /\ state' = [state EXCEPT ![o] = "Moved", ![t] = "Available"]
  /\ UNCHANGED <<loanOwner, loanKind, active>>
Drop(o) ==
  /\ o \in Owners /\ state[o] = "Available"
  /\ ~\E x \in active : loanOwner[x] = o
  /\ state' = [state EXCEPT ![o] = "Dropped"]
  /\ UNCHANGED <<loanOwner, loanKind, active>>
Next ==
  \/ \E o \in Owners : Create(o)
  \/ \E l \in Loans, o \in Owners : SharedBorrow(l,o)
  \/ \E l \in Loans, o \in Owners : MutableBorrow(l,o)
  \/ \E l \in Loans : EndBorrow(l)
  \/ \E o,t \in Owners : Move(o,t)
  \/ \E o \in Owners : Drop(o)
TypeOK ==
  /\ state \in [Owners -> {"Uninitialized","Available","Moved","Dropped"}]
  /\ active \subseteq Loans
  /\ loanKind \in [Loans -> {"None","Shared","Mutable"}]
NoMutableAlias ==
  \A o \in Owners : Cardinality({l \in active : loanOwner[l] = o /\ loanKind[l] = "Mutable"}) <= 1
MutableExcludesShared ==
  \A o \in Owners :
    (\E m \in active : loanOwner[m] = o /\ loanKind[m] = "Mutable") =>
      Cardinality({l \in active : loanOwner[l] = o}) = 1
MovedOrDroppedUnloaned ==
  \A o \in Owners : state[o] \in {"Moved","Dropped","Uninitialized"} =>
    ~\E l \in active : loanOwner[l] = o
Spec == Init /\ [][Next]_vars
THEOREM Spec => []TypeOK
THEOREM Spec => []NoMutableAlias
THEOREM Spec => []MutableExcludesShared
THEOREM Spec => []MovedOrDroppedUnloaned
=======================================================
