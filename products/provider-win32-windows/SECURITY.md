# Security: tfii-provider-win32-windows

It needs no special permission and never asks for administrator rights
(section 22). It reads windows through documented Win32 calls, opens other
processes with `PROCESS_QUERY_LIMITED_INFORMATION` and their tokens with
`TOKEN_QUERY` only, and changes nothing but the foreground and a minimised
window's state, which a focus needs (WR7). Its event hook runs out of
context, so no code of its own is loaded into another process. It uses no
undocumented interface: `IVirtualDesktopManager` is called for
`IsWindowOnCurrentVirtualDesktop` alone, never to move a window. Every value
it sends is bounded by the schema. The `unsafe` blocks it needs are all in
`src/win32/`, each with the reason it is sound (section 3). The repository's
SECURITY.md has the rest.
