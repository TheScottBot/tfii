# Actual contract evaluation: tfiid

The Plan stage record for the daemon. The environment, reference
implementations, dependencies and shared platform facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md` and are not repeated
here.

## Items this product owns

| Item | Where read or run | State on 10 December 2026 |
|---|---|---|
| Fuzzy matcher (WD8) | Shared record, section 7 and experiment 6 | Read and run; decision D4 open |
| The StopBath fixture and ranking (section 7, WE4) | Shared record, experiment 6, finding WF11 | Run; decision D2 open |
| Peer user check (section 11) | Shared record, section 7 | Read: `tokio` `UnixStream::peer_cred` gives the effective user id without `unsafe` in this project |
| Line bound before parsing (section 11, WD4) | Shared record, section 7 | Read: `LinesCodec::new_with_max_length`; an over long line ends the stream |
| How owned providers run (WD2) | Shared record, sections 5 and 8, experiment 3 | Not settled: Apple documents no rule; experiment 3 needs the author |
| Search latency target (Appendix A) | Shared record, experiment 6 | Run: p95 about 0.2 ms (`frizbee`) and 0.5 ms (`nucleo-matcher`) at 5,000 Things |
| Idle CPU and memory (Appendix A) | Experiment 6, second half | Not done: needs the window provider |
| Socket path (Appendix A) | WE5 | Not read yet; owned by WE5 |
