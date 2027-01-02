# Atto Mini

**No actors, no supervisors, no Atto Theatre, and no tenant VMs.**

These exclusions apply to every Mini target and build configuration. Compiler flags, library imports and optional concurrency cannot enable them.

Atto Mini is the actor-free, strict native AOT distribution of AttoLang. It uses Rust for the compiler and Cranelift for native object generation. It targets small downloads, low startup latency and deterministic ownership-based memory management.

## Guest execution requirements

Mini requires **full guest AOT** in development, debugging and production. Cranelift runs only at build time. The linked guest must run without the compiler. Reject unsupported paths before emitting executable code. Sealed Mini images forbid interpreters, first-use compilation, JIT optimization and JIT instrumentation.

[Guest linkage](https://github.com/atto-lang/atto-spec/blob/main/language/package-linkage-profiles-v1.md) and call dispatch are separate decisions. Mini requires static guest linkage. A call may select among targets already compiled into the image, subject to frontend support. This grants no permission to load new guest code, rebind code or upgrade actors.

Verify the linked executable independently of the compiler. Check guest and whole-process zero-GC requirements separately.

## Non-negotiable architecture

- Sealed full guest AOT: compile, link and execute a native program without runtime source compilation, JIT, interpreter, executable patching or implicit dynamic fallback. The compiler itself is not part of the guest.
- Zero guest tracing GC, with process zero-GC as a separate mandatory release gate for the supported native distribution. Use explicit ownership, borrowing, deterministic destruction and bounded allocation; do not admit unverified managed foreign runtimes.
- No actor syntax admission, scheduler, mailbox, supervision, actor heaps, placement, actor transport or actor hot loading. Reject actor-dependent code before executable IR; do not emulate actors with threads.
- Preserve canonical non-actor Atto semantics, including checked arithmetic, ownership-bang operations, types, errors, effects and capabilities. Unsupported features fail closed.
- No mandatory event loop or worker threads; optional non-actor concurrency is a later separately verified capability, not part of the initial core.
- Keep runtime and compiler dependencies separate. Use Cranelift for native object emission. The opt-in C16 and C32 paths export verified scalar MIR to a freestanding C cross-compiler. Both link at build time, with no Cranelift/JIT libraries in guest executables. No LLVM dependency.
- Reuse compatible frontend/lowering components with atto-source.cranelift and atto-source.rs rather than silently developing an incompatible dialect.

## Evidence and current status

Current compiler milestone: a restricted Linux x86_64 and AArch64 Cranelift AOT bootstrap accepts `main` with up to four signed-i64 parameters and checked runtime arithmetic (+, -, *, /). It emits an object exporting a status/output-pointer ABI. The parser accepts canonical pub fnc main(): int scalar entry syntax and selected hash-pinned scalar fixtures. Typed HIR and verified stack MIR are explicit stages; ordered single-assignment integer locals now lower through HIR/MIR; direct pure scalar calls now lower through explicit MIR Call instructions; recursive call graphs are rejected until a bounded recursion ABI exists. Local pure helpers accept up to five scalar arguments while the external entry remains limited to four. The ownership ledger checks every straight-line function before optimization. A standalone `drop! name;` ends the lifetime of an initialized scalar local. Earlier copies remain valid. Reading the local or dropping it twice is a compile error, even in unused functions. Parameters are outside this subset. Scalar lifetime termination emits no destructor. General loans, non-scalar moves, control-flow analysis and resource destruction remain future work. No zero-GC implementation, full-language AOT guest or performance result has yet been certified. The initial implementation must start with actual standalone native guest execution and negative tests, then expand capability-by-capability. See [implementation roadmap](https://github.com/atto-lang/atto-source.mini/issues).

Record compiler/source/fixture SHA, toolchain, target, artifact hash, executed guest results, linkage and memory evidence. Zero-step CI is NOT_EXECUTED. Distinguish no tracing collector from no allocations; prove deterministic cleanup, bounded failure and no managed dependency before claiming process zero-GC. Measure compressed distribution, cold compile, cold startup, RSS, binary size and throughput separately.

### Primitive type names

`int`, `i64` and `int64` name the same signed 64-bit type. Mini has no other
width yet: names such as `int32`, `uint64` and `boolean` are rejected with
`E_MINI_TYPE`. None of these names can be used for a function or a variable.

### Scalar local transfers

A plain scalar initializer and `copy! x` both preserve the source. Explicit
`take! x` and `move! x` transfer the binding and invalidate the old name.
The compiler checks every function before pruning, including unused helpers.

```atto
fnc main(): int {
    int x = 21;
    int saved = copy! x;
    int current = take! x;
    int next = move! current;
    return saved + next;
}
```

This subset requires a named local and a whole initializer. It rejects
moves from parameters, uses after transfer, double moves and attempts to
drop the old name. The general resource and borrowing rules remain outside
the scalar implementation.

### Straight-line ownership checks

HIR uses `ownership::finish_scope` to plan logical cleanup in reverse
acquisition order. Moves transfer the cleanup obligation. An explicit
drop discharges it. The same planner accepts shared and exclusive loan
events with unique IDs and inserts an end after each loan's last use.
It rejects conflicting access before that point. This applies only to
non-escaping straight-line events. Mini supports explicit scalar views of earlier locals.

```atto
fnc main(int n):int {
    int x=n;
    Borrow<int> a=borrow! x;
    int first=copy! a;
    BorrowMut<int> b=borrow! mut x;
    b.write(first+1);
    int second=copy! b;
    drop! x;
    return first+second;
}
```

Only a whole `copy!` initializer reads a view. Multiple shared loans may
overlap. An exclusive loan requires a non-const owner and prevents even
direct reads through the last use. Neither kind can escape, transfer,
reborrow or own cleanup. The proposed Mini spelling `b.write(expr);` updates
the owner through a live exclusive view. Each write uses one of the 64
local slots. Evaluation completes before the update. Earlier copies keep
their values, and an error stops execution even if a later write would
overwrite the result. Control flow joins and resource destructors remain
unimplemented.

### Integer byte operations

Mini admits signed 64-bit bitwise AND (`&`), truncating left shift (`<<<`),
and zero-fill right shift (`>>>`). Shift counts must be within 0 through 63.
A known invalid count fails compilation. A runtime invalid count returns
status 3 without publishing a result. Shift precedence is below arithmetic and
above bitwise AND. Parenthesize a bitwise operand in a comparison guard.

### Conditional returns

After local declarations, writes and drops, a function may finish with
nested return guards and a required fallback. Use `return` or statement-position `^`.

```atto
fnc main(int a, int b):int {
    if b eq 0 do
        return 0;
    fi

    if b == 1 do
        return a;
    else do
        return a/b;
    fi
}
```

Each condition evaluates left to right. Only the selected return runs.
All arms undergo ownership, call and constant arithmetic checks before
pruning. Conditions compare signed 64-bit values with `eq`, `==`, `!=`, `<`,
`<=`, `>` or `>=`. Grouped predicate expressions support short-circuiting
`&&` and `||`, with conjunction binding more tightly. Use `if … do` and `elif … do` for statement guards.
The optional `do` after `else` goes on the same line as `else`. Start a
nested ordinary `if` on the next line. Bare statement `then` remains
available for migration only. Scalar bindings also accept `let name: int = expression;`
and `let int name = expression;`. Use `elif` for a chained comparison.
Same-line `else if` and `elseif` are aliases.
An `if` on the line after `else` starts a nested statement with its own `fi`.
Each nested arm must return. Arms can declare scalar locals, borrow,
write through exclusive views, move and drop. Siblings can reuse names
but cannot see each other's bindings. Visible names cannot be shadowed.
Only selected initializers execute, including unused ones. All arms share
the 64-slot compiler budget. Loops and general fallthrough joins remain
outside this source subset.

On Linux AMD64, run `python3 ci/test_return_parity.py --attoc /path/to/attoc`
after building Mini. The test compares the same source against independent
expected results in linked Mini binaries and Rust compiler WebAssembly
guests. Without `--attoc` it checks Mini alone.

### Control-flow ownership verification

The compiler cross-checks each scalar function's implicit cleanup order
against the ownership graph verifier before pruning. Internal graphs can
branch, loop and exit by return or error. A loan survives a loop edge when
the next iteration needs it. Every reachable incoming state must permit
an access. Cleanup follows reverse acquisition order on each path.

The verifier accepts up to 128 blocks, 1,024 events and 1,024 distinct
block-entry states, with a total processing budget of 65,536 block and
event visits. Exceeding a bound rejects the graph. Owner slots are
single-assignment and each loan has a unique definition site. Source guards use this verifier.
Loops and executable destructors remain unsupported in source.

### Freestanding 16-bit pointer export

Build with `cargo build --locked --features freestanding-c16` and run
`target/debug/atto-mini emit-c16 < program.atto > guest.c`.
The two-pointer contract below also applies to C16. The generated static
assertions require 16-bit pointers and C int, even on an 8-bit AVR.
Guest arithmetic stays signed 64-bit.

Run `python3 ci/test_c16.py` with the Python dependencies of the C32
suite. The test host uses AVR GCC with libgcc and simavr for ATmega328P.
The MSP430 small-model test uses external Clang and LLD 19 with MSPDebug.
These tools are separate from the Mini compiler and guest runtime.
Each direct-entry fixture receives four arguments in simulated RAM.
Tests compare the unchanged arguments, output and status on return.
This checks CPU execution only. No board reset or peripheral model is
assumed for these targets.

### Freestanding 32-bit export

Build with `cargo build --locked --features freestanding-c32` and run
`target/debug/atto-mini emit-c32 < program.atto > guest.c`. This explicit
export uses the same ownership, MIR verification and reachability checks as
object emission. The default build omits it. No cross-compiler runs inside Mini.

The C32 ABI is `int atto_mini_eval(const word *args, word *out)`. Supply
one aligned unsigned 64-bit word per parameter in declaration order and
separate writable result storage. Words encode two’s-complement signed
integers. Status 0 writes the result. Overflow (1), division by zero (2),
and invalid shift distance (3) leave it unchanged. This pointer ABI differs from the 64-bit register ABI.

On Linux with ARM bare-metal GCC, RISC-V bare-metal GCC, Unicorn 2.1.4 and
pyelftools 0.33, run `python3 ci/test_c32.py --flash 4096 --stack 512`.
These byte limits apply to each test image. The harness admits only RX text,
checks static GCC frame reports against linked symbols and uses the
longest path in GCC's emitted call graph. Each function contributes its
own frame plus its largest callee depth. Sibling calls do not accumulate.
Unknown frames, cycles and incomplete evidence fail the check. The bound
assumes GCC reports every direct call and static frame accurately. It excludes caller buffers, interrupts, startup and board
reserved memory. It executes Cortex-M4, RV32IM and RV32I machine code from
a direct entry in emulation. It does not produce board firmware.

### Cortex-M4 reset and interrupt probe

After building with `freestanding-c32`, install QEMU system ARM and run
`python3 ci/test_mps2.py` with the same Python dependencies as the C32 suite.
This test boots a raw image on the MPS2 AN386 model. The startup code in
`runtime/mps2` initializes data and BSS before entering `mini_board_main`.
The probe supplies SVC and IRQ0 handlers, pends IRQ0 through the NVIC,
calls the compiled guest and reports the result through UART0. Unhandled
exceptions stop in the default handler.

The linker limits the image to 16 KiB of flash and 8 KiB of SRAM,
reserving 2 KiB for the stack. This reservation does not prove worst-case
stack depth. The address map and 32 external interrupt slots are specific
to this test profile. Physical boards require their own startup validation.

### Freestanding ARM64 scalar probe

Build with `cargo build --locked --features freestanding-arm64` and pass
`emit-object --target=aarch64-unknown-none` to emit a little-endian ELF
object. The target feature is disabled by default. The exported
`atto_mini_eval` function takes the signed 64-bit arguments followed by
an output pointer. Status 0 publishes a value. Overflow (1), division
by zero (2), and invalid shift distance (3) leave the output unchanged.

On Linux AMD64 with rust-lld, binutils, Unicorn 2.1.4 and pyelftools 0.33,
run `python3 ci/test_bare_arm64.py`. The harness links without libraries
and supplies registers, a 4 KiB stack and an output page. It executes
the compiled guest directly in CPU emulation. Add `--exhaustive-capacity`
to execute the full canonical capacity-growth matrix. The stack limit
applies to this fixture only. Board startup, interrupts, physical devices and
worst-case timing remain unqualified.

### Freestanding RV64 scalar probe

Build with `cargo build --locked --features freestanding-rv64` and use
`emit-object --target=riscv64gc-unknown-none-elf`. This opt-in target
uses the same checked scalar contract as ARM64. Four signed 64-bit
arguments occupy a0–a3 and the output pointer goes in a4. The status
returns in a0. Only read the output on success.

With the same host dependencies as the ARM64 test, run
`python3 ci/test_bare_arm64.py --target rv64`. The harness calls the
linked entry directly under emulation. This covers neither RV32 nor board
initialization. The Mini runtime exclusions apply unchanged.

### Linux cross-compilation

The default compiler emits native objects. Build with `cargo build --locked --features cross-linux` to enable explicit Linux targets. For example, run the following from the repository root on an x86_64 Linux host with GCC, the AArch64 GNU cross-toolchain and QEMU user mode installed.

```sh
target/debug/atto-mini emit-object --target=aarch64-unknown-linux-gnu < tests/conformance/atto-scalar-v1/canonical-add.atto > guest.o
bash ci/test_cross_linux.sh
```

The other accepted triple is `x86_64-unknown-linux-gnu`. The harness runs static AMD64 guests locally and AArch64 guests under QEMU. It checks the ELF header, entry point behavior, four-argument calls and unchanged output on arithmetic failure. This covers Linux process execution only. Bare-metal startup and physical ARM hardware remain unqualified.

## Shared contracts

- [atto-spec](https://github.com/atto-lang/atto-spec)
- [atto-common-source](https://github.com/atto-lang/atto-common-source)
- [atto-target-profiles](https://github.com/atto-lang/atto-target-profiles)
- [atto-platform-conformance](https://github.com/atto-lang/atto-platform-conformance)
- [atto-compilers-parity-testing](https://github.com/atto-lang/atto-compilers-parity-testing)
- [atto-source.cranelift](https://github.com/atto-lang/atto-source.cranelift)
- [Organization governance](https://github.com/atto-lang/.github/blob/main/AGENTS.md)
- [AOT and zero-GC policy](https://github.com/atto-lang/.github/blob/main/docs/AOT_ZERO_GC_DYNAMISM_POLICY.md)

All feature and performance statements are targets until supported by exact-head evidence.

## AI implementation handoff (proposed rollout)

This roadmap is a target, not evidence of implemented features. Before coding, read organization and repository AGENTS.md, inspect the current main tree, open PRs and issues, and reconcile this plan with current normative specifications. Reuse existing implementations rather than duplicating them. Mark each milestone PLANNED, PARTIAL, IMPLEMENTED or VERIFIED with links and exact evidence; initial status is unassessed unless stated above.

### Phase 1

- [ ] Reproduce standalone native bootstrap and inventory supported syntax against atto-spec; pin compiler, fixtures and toolchain.
- [ ] Add positive, negative and regression fixtures; record reproducible commands and exact-head results before advancing.

### Phase 2

- [ ] Reuse canonical frontend; extend typed HIR/MIR to control flow, aggregates, flattened layouts, calls and bounded recursion.
- [ ] Add positive, negative and regression fixtures; record reproducible commands and exact-head results before advancing.

### Phase 3

- [ ] Connect ownership ledger to source CFG; implement non-scalar moves, loans, escape analysis, deterministic destruction and negative lifetime cases.
- [ ] Add positive, negative and regression fixtures; record reproducible commands and exact-head results before advancing.

### Phase 4

- [ ] Extend native object emission, ABI, static linking and explicitly approved dynamic linkage; reject actor syntax and unsupported capabilities.
- [ ] Add positive, negative and regression fixtures; record reproducible commands and exact-head results before advancing.

### Phase 5

- [ ] Add native guest conformance across target profiles; verify no JIT/interpreter/collector dependencies, allocation failure and cleanup.
- [ ] Add positive, negative and regression fixtures; record reproducible commands and exact-head results before advancing.

### Phase 6

- [ ] Qualify release distribution with reproducible artifacts, cold startup, RSS, size and throughput; keep process zero-GC separate from guest claims.
- [ ] Add positive, negative and regression fixtures; record reproducible commands and exact-head results before advancing.

## Delivery and acceptance gates

- Create a scoped draft PR for each work package with dependencies, changes, tests, evidence and blockers. Resolve conflicts semantically; stack dependent changes in order and requalify changed trees.
- Keep canonical semantics in [atto-spec](https://github.com/atto-lang/atto-spec); coordinate [compiler parity](https://github.com/atto-lang/atto-compilers-parity-testing) and [platform conformance](https://github.com/atto-lang/atto-platform-conformance). Track unsupported features explicitly across Java, Rust, LLVM, Forge, .NET, Cranelift, Wasm, JS and Wasmtime where applicable.
- Record exact source/head/tree SHA, toolchain, commands, executed steps, fixture counts, negative controls, artifact digests and receipt URLs. Zero-step/no-runner CI is NOT_EXECUTED. Never infer success from a green empty job. Use an authorized mirror only under source-export policy, without secrets or cross-org checkout.
- Separate unit tests, guest execution, bounded model checking, solver results and machine-checked proofs. Document assumptions and bounds; UNKNOWN is not PASS.
- Preserve Mini’s actor-free boundary, cancellation cleanup, deterministic ownership and strict AOT/zero-GC targets where applicable. Reject unsupported paths rather than silently falling back.
- At handoff, update this roadmap with completed phase, remaining tasks, exact PRs/SHAs, reproducible evidence and the next smallest independently testable task. Do not mark a feature complete merely because a PR exists.

<!-- shared-stdlib:begin -->
## Shared core, alloc and std source

Portable library code for every Atto compiler is maintained once in
[atto-lang/atto-common-source/stdlib](https://github.com/atto-lang/atto-common-source/tree/main/stdlib).
The target is that 50–80% of each compiler's `core`, `alloc` and `std` code comes from there
([plan](https://github.com/atto-lang/atto-common-source/blob/main/docs/STDLIB_SHARING_PLAN_V1.md)).

This repository does not pin any shared unit yet. When it starts shipping library code:

* **Write portable library code in atto-common-source, not here.** That covers algorithms,
  data structures, policies, codecs and checked arithmetic written in Atto. Keep only
  compiler-specific code here: primitive bindings, runtime adapters and backend-only exports.
* **Pin shared files; never copy them by hand** or from another compiler. Pins live in
  `vendor/atto-stdlib/lock.json` and are written by the `atto-stdlib` tool.
* Use the lowest layer a unit qualifies for: `core` (no heap, no OS), then `alloc`, then `std`.
* Check that this compiler accepts a unit before pinning it. A pin records source identity; it
  does not show that the unit compiles or runs here.

For the lock format and commands, see
[shared core, alloc and std source](https://github.com/atto-lang/atto-common-source/blob/main/docs/SHARED_STDLIB.md).
<!-- shared-stdlib:end -->

### RISC-V machine-mode startup

Build with `cargo build --locked --features freestanding-c32,freestanding-rv64`.
Run `python3 ci/test_virt.py` on Linux with bare-metal RISC-V GCC, pyelftools
and QEMU system RV32 and RV64. The test boots raw images on a single
`virt` hart. RV32 uses the C32 pointer ABI. RV64 uses the Cranelift ELF
and LP64D calling convention. Neither guest needs a firmware runtime.

The startup in `runtime/virt` sets the global and stack pointers, installs
a direct trap vector, copies data and clears BSS. Interrupts remain masked.
Only a machine-mode ECALL resumes. The test checks illegal instructions
and damaged initializers in separate boots. The model reserves 16 KiB
for the image and 8 KiB for RAM including 2 KiB for the stack. The stack
reservation is a linker constraint, not a worst-case depth guarantee.
