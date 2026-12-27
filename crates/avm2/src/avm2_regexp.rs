//! Clean-room ECMAScript / Flash (AVM2) RegExp core for RustFlash.
//!
//! Design notes:
//!
//! * Everything operates on UTF-16 code units, exactly like Flash: pattern
//!   literals, `.`, character classes and all reported match/capture indices
//!   are UTF-16 code units, not bytes or Rust `char`s. Non-BMP characters in
//!   the pattern are two independent code units (two `Char` instructions).
//! * Compilation is a two-stage pipeline: a recursive-descent parser builds
//!   a small AST, which is then flattened into a Thompson-style instruction
//!   program (`Inst`).
//! * Execution is an iterative backtracking VM with an explicit choice stack
//!   and an undo log for capture slots. There is no recursion at match time,
//!   so arbitrarily long inputs cannot overflow the stack.
//! * Unbounded loops compile to `Inst::LoopHead`. When the loop body can
//!   match empty (statically computed), the head carries the position of the
//!   most recent iteration in a dedicated "entry slot"; if an iteration
//!   consumes zero code units the head jumps to the loop exit, which makes
//!   patterns like `/(?:)*/ ` or `/(a?)*b/` terminate. Entry slots live in
//!   the capture-slot array and are saved/restored through the same undo log
//!   as captures, so backtracking always sees the entry position belonging
//!   to the current search path.
//! * Catastrophic backtracking is prevented with failure memoization: for
//!   every program counter the compiler computes whether a `Backref`, a
//!   checked `LoopHead`, or a `LookRet` instruction is reachable (all three
//!   read path-dependent state). For the remaining PCs - the vast majority
//!   of real patterns - a failed `(pc, position)` state is recorded and
//!   never re-explored, bounding the work to roughly O(program x text).
//!   This makes classic evil patterns like `/(a+)+b/` against long runs
//!   complete in linear time. Nullable loops, lookaheads and backreferences
//!   fall back to plain backtracking for the affected regions (still
//!   loop-free and stack-safe).
//! * Lookaheads are compiled inline: `(?=X)` / `(?!X)` emit a `Look`
//!   instruction, the subprogram X, and a `LookRet`. A sentinel on the
//!   choice stack detects subprogram exhaustion so negative lookaheads can
//!   succeed when X fails, while positive lookaheads fail when X fails.
//!   Captures made inside a successful lookahead persist (ECMAScript).
//!
//! Flags: `g` (global, only affects `replace`/`replace_with` iteration),
//! `i` (case-insensitive: ASCII + Latin-1 folding), `m` (multiline anchors),
//! `s` (dot matches newline), `x` (extended: unescaped ASCII whitespace and
//! `#` line comments outside character classes are ignored). `flags()`
//! returns the canonical order `g`, `i`, `m`, `s`, `x`. Any other flag is
//! rejected.
//!
//! Named capture groups `(?P<name>...)` and `(?<name>...)` are supported and
//! reported by [`Regex::capture_names`]; `(?#...)` is an ignored comment
//! group (zero-width, no capture).
//!
//! Known deviations, deliberate and documented:
//! * Lookbehind (`(?<=`, `(?<!`), inline flag groups and
//!   `\p{...}` are rejected with an error string.
//! * A backreference to a group that never participated in the match matches
//!   the empty string (modern ECMAScript behavior).
//! * `$0` in replacement templates is treated as a literal (groups are
//!   `$1..$99`).
//! * All public indices are UTF-16 code units; there is no byte/char mode.

include!("avm2_regexp/regex_engine.rs");
include!("avm2_regexp/tests.rs");
