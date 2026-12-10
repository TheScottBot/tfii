# Actual contract evaluation: browser-bridge

The Plan stage record for the extension and native host. Shared facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`; the full browser reading
is `shared/docs/evaluation/reading/browsers.md`.

## Items this product owns

| Item | Where read or run | State on 10 December 2026 |
|---|---|---|
| Manifest locations and keys (Appendix A) | Shared record, section 6 | Read from documentation and source; one file per browser |
| Host parent process as anchor (section 10) | Shared record, section 6 | Read from source: the browser's main process in Chromium and Firefox |
| Concurrent hosts per browser | Shared record, section 6 | Read from source: one host per connection |
| Framing and size bounds | Shared record, section 6 | Read: 1 MiB both directions is the safe bound |
| Permissions and private windows (section 10) | Shared record, section 6 | Read: `tabs` and `nativeMessaging`; `spanning` mode |
| Focus brings the browser forward (Appendix A) | Shared record, section 6, finding WF8 | Read from source; experiment 5 decides |
| Firefox signing and extension ids (WD14) | Shared record, section 6 | Read |
| Experiment 5 | Shared record, section 8 | Not done: Chrome and Edge are not installed |
