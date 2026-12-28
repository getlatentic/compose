---------------------------- MODULE SharedNote ----------------------------
(* One live copy of a note, the windows showing it, and its file on disk.   *)
(* Text is the set of edits it holds, so "lost" means an edit is missing.   *)
(* Where an edit lands when two windows type at once is the editor's        *)
(* rebasing, which this does not model.                                     *)
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS Windows, Typed, Outside, SwapSave

VARIABLES log,      \* the live copy: every edit accepted, in order
          got,      \* got[w]: the accepted edits window w has applied
          pending,  \* pending[w]: typed in w, not yet seen back from the copy
          push,     \* push[w]: the one push on its way, or None
          net,      \* updates on their way to windows, in no order
          disk,     \* the edits in the file
          base,     \* the edits in the file when the copy last matched it
          save,     \* the save under way
          typed, outside

vars == <<log, got, pending, push, net, disk, base, save, typed, outside>>
None == [at |-> 99, edits |-> <<>>]
Idle == [step |-> "idle", text |-> {}]
Range(s) == {s[i] : i \in 1..Len(s)}
Drop(s, S) == SelectSeq(s, LAMBDA e : e \notin S)
Suffix(s, n) == SubSeq(s, n + 1, Len(s))
RECURSIVE AsSeq(_)
AsSeq(S) == IF S = {} THEN <<>> ELSE LET e == CHOOSE x \in S : TRUE IN <<e>> \o AsSeq(S \ {e})
Tell(at, edits) == {[to |-> w, at |-> at, edits |-> edits] : w \in Windows}

Init == /\ log = <<>> /\ got = [w \in Windows |-> <<>>] /\ pending = [w \in Windows |-> <<>>]
        /\ push = [w \in Windows |-> None] /\ net = {} /\ disk = {} /\ base = {}
        /\ save = Idle /\ typed = {} /\ outside = {}

Type(w) == \E n \in 1..Typed :
  /\ <<w, n>> \notin typed /\ (n = 1 \/ <<w, n - 1>> \in typed)
  /\ typed' = typed \cup {<<w, n>>}
  /\ pending' = [pending EXCEPT ![w] = Append(@, <<w, n>>)]
  /\ UNCHANGED <<log, got, push, net, disk, base, save, outside>>

Send(w) == /\ push[w] = None /\ pending[w] # <<>>
           /\ push' = [push EXCEPT ![w] = [at |-> Len(got[w]), edits |-> pending[w]]]
           /\ UNCHANGED <<log, got, pending, net, disk, base, save, typed, outside>>

\* Taken only when written against the newest version. A stale push is
\* answered with what the window has not seen, and it sends again.
Answer(w) ==
  /\ push[w] # None
  /\ push' = [push EXCEPT ![w] = None]
  /\ IF push[w].at = Len(log)
     THEN /\ log' = log \o push[w].edits
          /\ net' = net \cup Tell(Len(log), push[w].edits)
     ELSE /\ log' = log
          /\ net' = net \cup {[to |-> w, at |-> push[w].at, edits |-> Suffix(log, push[w].at)]}
  /\ UNCHANGED <<got, pending, disk, base, save, typed, outside>>

\* Updates may arrive late, twice or out of order.
Receive(m) ==
  /\ LET w == m.to  have == Len(got[w])  last == m.at + Len(m.edits) IN
     IF m.at > have
     THEN /\ net' = (net \ {m}) \cup {[to |-> w, at |-> have, edits |-> Suffix(log, have)]}
          /\ UNCHANGED <<got, pending>>
     ELSE /\ net' = net \ {m}
          /\ LET new == IF last <= have THEN <<>> ELSE Suffix(m.edits, have - m.at) IN
             /\ got' = [got EXCEPT ![w] = @ \o new]
             /\ pending' = [pending EXCEPT ![w] = Drop(@, Range(new))]
  /\ UNCHANGED <<log, push, disk, base, save, typed, outside>>

OtherApp == \E o \in 1..Outside :
  /\ <<"app", o>> \notin outside
  /\ outside' = outside \cup {<<"app", o>>}
  /\ disk' = disk \cup {<<"app", o>>}
  /\ UNCHANGED <<log, got, pending, push, net, base, save, typed>>

Merge(found) == LET new == AsSeq(found \ Range(log)) IN
  /\ log' = log \o new
  /\ net' = IF new = <<>> THEN net ELSE net \cup Tell(Len(log), new)

Notice == /\ save.step = "idle" /\ disk # base /\ Merge(disk) /\ base' = disk
          /\ UNCHANGED <<got, pending, push, disk, save, typed, outside>>

SaveCheck == /\ save.step = "idle" /\ disk = base /\ Range(log) # base
             /\ save' = [step |-> "write", text |-> Range(log)]
             /\ UNCHANGED <<log, got, pending, push, net, disk, base, typed, outside>>

\* SwapSave: the new file and the old one change places in one step, so the
\* old one is in hand to look at. Otherwise it is replaced unseen.
SaveWrite == /\ save.step = "write"
             /\ disk' = save.text /\ base' = save.text /\ save' = Idle
             /\ IF SwapSave THEN Merge(disk) ELSE UNCHANGED <<log, net>>
             /\ UNCHANGED <<got, pending, push, typed, outside>>

Next == \/ \E w \in Windows : Type(w) \/ Send(w) \/ Answer(w)
        \/ \E m \in net : Receive(m)
        \/ OtherApp \/ Notice \/ SaveCheck \/ SaveWrite

Spec == Init /\ [][Next]_vars
        /\ \A w \in Windows : WF_vars(Send(w)) /\ WF_vars(Answer(w))
        /\ WF_vars(\E m \in net : Receive(m))
        /\ WF_vars(Notice) /\ WF_vars(SaveCheck) /\ WF_vars(SaveWrite)

TypingKept   == \A e \in typed : e \in Range(log) \cup Range(pending[e[1]])
OtherAppKept == \A e \in outside : e \in Range(log) \cup disk
OnceOnly     == Len(log) = Cardinality(Range(log))
SameText     == \A w \in Windows : got[w] = SubSeq(log, 1, Len(got[w]))
Settled == /\ disk = typed \cup outside /\ Range(log) = disk
           /\ \A w \in Windows : got[w] = log /\ pending[w] = <<>>
Settles == <>[]Settled
===========================================================================
