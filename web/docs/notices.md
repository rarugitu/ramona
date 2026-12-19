# Licence and third-party notices

Ramona is open source, licensed under the MIT License. Copyright 2026 pieszynski and rarugitu.

The interface of Ramona contains no third-party code. The emulation core is compiled together with the parts of the Rust standard library that it uses, and those parts are in the file the app loads:

| Part | Copyright | Licence |
|---|---|---|
| The Rust standard library | The Rust Project Developers; for one part, The Crossbeam Project Developers | Apache-2.0 or MIT |
| Character tables in the standard library | Unicode, Inc. | Unicode-3.0 |
| compiler_builtins, the arithmetic and memory routines of the compiler | The Rust Project Developers; University of Illinois at Urbana-Champaign | Apache-2.0 with LLVM exception, and Apache-2.0 or MIT |
| dlmalloc, the memory allocator | Alex Crichton | Apache-2.0 or MIT |

The texts of these licences follow.
