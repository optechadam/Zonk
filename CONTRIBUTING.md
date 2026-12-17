# Contributing to Zonk

Zonk is in early development. For anything bigger than a small fix, please open an issue first.

## Set up

Install [Rust](https://rustup.rs). The right version is picked up from `rust-toolchain.toml`. Then install the tools the checks use:

```sh
cargo install --locked just cargo-nextest cargo-deny cargo-shear
```

## Check your change

```sh
just fmt
just lint
just test
just test-doc
just deny
```

Start your branch from `dev` and open your pull request into `dev`. GitHub runs the same checks on it, builds the program for the Raspberry Pi, and makes sure every commit is signed off.

- Add tests for new behavior and for bugs you fix.
- Keep user-facing words short and kind. [brand/README.md](brand/README.md) explains how Zonk talks.
- Use dependencies from crates.io only.
- Never commit passwords, keys or private network addresses.

## Sign off your commits

Every commit needs a sign-off, which says you agree to the [Developer Certificate of Origin](https://developercertificate.org): you wrote the change, or you have the right to submit it under this project's license. Add it with:

```sh
git commit -s
```
