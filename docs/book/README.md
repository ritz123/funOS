# FunOS Teaching Book

This is a classroom-friendly, book-style guide to the FunOS kernel.

It is written for students who are learning:

- how an x86_64 machine boots into a Rust kernel,
- how low-level OS mechanisms are layered,
- how to read and reason about real kernel code.

## How to read this book

1. Start with the control-flow story in `01-power-up-control-flow.md`.
2. Use `02-function-atlas.md` as your API and implementation reference.
3. Use `03-design-best-practices.md` to discuss architecture trade-offs and coding discipline.
4. Use `04-teaching-labs.md` as classroom exercises and demos.

## Table of contents

- [Preface](./00-preface.md)
- [Chapter 1: Power-up control flow](./01-power-up-control-flow.md)
- [Chapter 2: Function atlas (code reference)](./02-function-atlas.md)
- [Chapter 3: Design and best practices](./03-design-best-practices.md)
- [Chapter 4: Teaching labs and demos](./04-teaching-labs.md)

## Who this is for

- Students seeing `no_std` kernels for the first time.
- Instructors who want a guided narrative plus a precise reference.
- Practitioners who want to connect CPU/ISA concepts to Rust code.

## Reference set used by this book

- Existing deep reference: `../CODEBASE_LOW_LEVEL.md`
- Project roadmap: `../../PLAN.md`
- Project quickstart: `../../README.md`
