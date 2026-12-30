# benilla's `winit` fork: what differs from upstream, and how to check

Upstream: [`rust-windowing/winit`](https://github.com/rust-windowing/winit), Apache-2.0, version
`0.30.13`, the version the workspace lock resolves to. Wired in through `[patch.crates-io]` in the
workspace root. The crate is copied from the cargo registry as published (`src/`, `build.rs`,
`Cargo.toml`, `README.md` and `LICENSE`); the registry's lock and metadata files, the docs, the
examples and the tests are left out, and with them their `[[example]]` and `[[test]]` tables and the
`include` list in `Cargo.toml`.

## Why a fork exists at all

On Windows a mouse that reports some thousands of times a second stops the frames while it moves.
Windows hands out `WM_PAINT`, which carries `RedrawRequested` and so runs a Bevy frame, only when no
other message waits, and upstream's loop dispatches every message it can peek first. When moves
arrive as fast as they are handled the paint never comes. The loop is private, so nothing outside
the crate can change it.

## Patch: `src/platform_impl/windows/event_loop.rs`

- `dispatch_peeked_messages`: after 1 ms on other messages, a `WM_PAINT` that is waiting goes first.
- `WM_INPUT`: after its own report, the rest of the raw input queue is taken in blocks.

## Patch: `src/platform_impl/windows/raw_input.rs`

`drain_raw_input_buffer`: `GetRawInputBuffer` in blocks of 64 records, each handled as its message
would be. No report is dropped or summed. Reports queued behind a button's message are now handled
ahead of it, by at most the reports of one frame. A 32-bit build keeps upstream's messages.

## How to check

`grep -rn "benilla:" third_party/winit/src` lists each change. A window sent 8,000 `WM_MOUSEMOVE` a
second, 40 us of work on each and 4 ms a frame, drew 14 frames a second with a wait over 6 s on
upstream, and over 130 with the patch.
