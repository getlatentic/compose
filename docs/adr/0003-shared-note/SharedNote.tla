---------------------------- MODULE SharedNote ----------------------------
(* One live copy of a note, the windows showing it, and its file on disk.   *)
(* Text is the set of edits it holds, so "lost" means an edit is missing.   *)
(* Where an edit lands when two windows type at once is the editor's        *)
(* rebasing, which this does not model.                                     *)
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS Windows, Typed, Outside, SwapSave, CheckRead

VARIABLES log,      \* the live copy: every edit accepted, in order
          got,      \* got[w]: the accepted edits window w has applied
          pending,  \* pending[w]: typed in w, not yet seen back from the copy
          push,     \* push[w]: the one push on its way, or None
          net,      \* updates on their way to windows, in no order
          disk,     \* the edits in the file
          base,     \* the edits in the file when the copy last matched it
          save,     \* the save under way
          read,     \* a read of the file under way: it ends after it began
          known,    \* how often base changed, to tell an old read by
          gone,     \* edits the copy had, and took out as another app's doing
          typed, outside

file == <<disk, base, save, read, known, gone>>
vars == <<log, got, pending, push, net, file, typed, outside>>
None == [at |-> 99, edits |-> <<>>]
Idle == [step |-> "idle", text |-> {}, old |-> {}]
NoRead == [step |-> "idle", text |-> {}, known |-> 0]
Range(s) == {s[i] : i \in 1..Len(s)}
Drop(s, S) == SelectSeq(s, LAMBDA e : e \notin S)
Suffix(s, n) == SubSeq(s, n + 1, Len(s))
RECURSIVE AsSeq(_)
AsSeq(S) == IF S = {} THEN <<>> ELSE LET e == CHOOSE x \in S : TRUE IN <<e>> \o AsSeq(S \ {e})
Tell(at, edits) == {[to |-> w, at |-> at, edits |-> edits] : w \in Windows}

Init == /\ log = <<>> /\ got = [w \in Windows |-> <<>>] /\ pending = [w \in Windows |-> <<>>]
        /\ push = [w \in Windows |-> None] /\ net = {} /\ disk = {} /\ base = {}
        /\ save = Idle /\ read = NoRead /\ known = 0 /\ gone = {} /\ typed = {} /\ outside = {}

Type(w) == \E n \in 1..Typed :
  /\ <<w, n>> \notin typed /\ (n = 1 \/ <<w, n - 1>> \in typed)
  /\ typed' = typed \cup {<<w, n>>}
  /\ pending' = [pending EXCEPT ![w] = Append(@, <<w, n>>)]
  /\ UNCHANGED <<log, got, push, net, file, outside>>

Send(w) == /\ push[w] = None /\ pending[w] # <<>>
           /\ push' = [push EXCEPT ![w] = [at |-> Len(got[w]), edits |-> pending[w]]]
           /\ UNCHANGED <<log, got, pending, net, file, typed, outside>>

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
  /\ UNCHANGED <<got, pending, file, typed, outside>>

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
  /\ UNCHANGED <<log, push, file, typed, outside>>

OtherApp == \E o \in 1..Outside :
  /\ <<"app", o>> \notin outside
  /\ outside' = outside \cup {<<"app", o>>}
  /\ disk' = disk \cup {<<"app", o>>}
  /\ UNCHANGED <<log, got, pending, push, net, base, save, read, known, gone, typed>>

\* What another app made of `was`. An edit it lacks is one that app took out,
\* which no app here does.
Merge(was, found) == LET new == AsSeq(found \ Range(log)) IN
  /\ log' = log \o new
  /\ net' = IF new = <<>> THEN net ELSE net \cup Tell(Len(log), new)
  /\ gone' = gone \cup (was \ found)

\* The watcher says the file changed, by whoever.
ReadStart == /\ read.step = "idle" /\ disk # base
             /\ read' = [step |-> "started", text |-> {}, known |-> known]
             /\ UNCHANGED <<log, got, pending, push, net, disk, base, save, known, gone, typed, outside>>

ReadFile == /\ read.step = "started"
            /\ read' = [read EXCEPT !.step = "ended", !.text = disk]
            /\ UNCHANGED <<log, got, pending, push, net, disk, base, save, known, gone, typed, outside>>

\* A text from before a save, or during one, says nothing sure of the file now.
ReadTaken ==
  /\ read.step = "ended" /\ read' = NoRead
  /\ IF read.text # base /\ (~CheckRead \/ (save.step = "idle" /\ read.known = known))
     THEN Merge(base, read.text) /\ base' = read.text /\ known' = known + 1
     ELSE UNCHANGED <<log, net, base, known, gone>>
  /\ UNCHANGED <<got, pending, push, disk, save, typed, outside>>

SaveStart == /\ save.step = "idle" /\ Range(log) # base
             /\ save' = [step |-> "write", text |-> Range(log), old |-> {}]
             /\ UNCHANGED <<log, got, pending, push, net, disk, base, read, known, gone, typed, outside>>

\* SwapSave: the new file and the old one change places in one step, so the
\* old one is in hand to look at. Otherwise it is replaced unseen.
SaveWrite == /\ save.step = "write" /\ disk' = save.text
             /\ save' = [save EXCEPT !.step = "written", !.old = IF SwapSave THEN disk ELSE base]
             /\ UNCHANGED <<log, got, pending, push, net, base, read, known, gone, typed, outside>>

SaveDone == /\ save.step = "written" /\ Merge(base, save.old)
            /\ base' = save.text /\ known' = known + 1 /\ save' = Idle
            /\ UNCHANGED <<got, pending, push, disk, read, typed, outside>>

Next == \/ \E w \in Windows : Type(w) \/ Send(w) \/ Answer(w)
        \/ \E m \in net : Receive(m)
        \/ OtherApp \/ ReadStart \/ ReadFile \/ ReadTaken
        \/ SaveStart \/ SaveWrite \/ SaveDone

Spec == Init /\ [][Next]_vars
        /\ \A w \in Windows : WF_vars(Send(w)) /\ WF_vars(Answer(w))
        /\ WF_vars(\E m \in net : Receive(m))
        /\ WF_vars(ReadStart) /\ WF_vars(ReadFile) /\ WF_vars(ReadTaken)
        /\ WF_vars(SaveStart) /\ WF_vars(SaveWrite) /\ WF_vars(SaveDone)

TypingKept   == \A e \in typed : e \in Range(log) \cup Range(pending[e[1]])
OtherAppKept == \A e \in outside : e \in Range(log) \cup disk \cup save.old
NothingUndone == gone = {}
OnceOnly     == Len(log) = Cardinality(Range(log))
SameText     == \A w \in Windows : got[w] = SubSeq(log, 1, Len(got[w]))
Settled == /\ disk = typed \cup outside /\ Range(log) = disk
           /\ \A w \in Windows : got[w] = log /\ pending[w] = <<>>
Settles == <>[]Settled
===========================================================================
