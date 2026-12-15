# Implementation deviations: tfii-provider-win32-windows

Every departure in the window provider from a contract, from the project
specification, or from the engineering datum, with the rule, what is done
instead, the reason, the author's decision and the covering test.

## Restoring with ShowWindowAsync

- **Rule:** section 9 (specification revision 27) restores a minimised
  window with `ShowWindow` `SW_RESTORE` before `SetForegroundWindow`.
- **Instead:** `ShowWindowAsync` `SW_RESTORE`, then `SetForegroundWindow`,
  then the same confirmation by looking.
- **Reason:** for another process's window, `ShowWindow` sends a message and
  waits for that window's thread, so a hung application would hold the
  provider's one loop, and every focus and update with it. `ShowWindowAsync`
  posts it. The confirmation wait covers the restore taking effect.
- **Decision:** awaiting the author.
- **Tests:** `focus::a_minimised_window_is_restored_then_brought_forward_then_focused`
  and `focus::a_window_in_front_but_still_minimised_is_not_focused`.
