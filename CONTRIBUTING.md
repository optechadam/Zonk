# Contributing to Zonk

Zonk is in early development. For anything bigger than a small fix, please open an issue first.

[docs/architecture.md](docs/architecture.md) explains how Zonk is designed, and [docs/blocks.md](docs/blocks.md) lists the blocks.

## Set up

Install [Rust](https://rustup.rs). The right version is picked up from `rust-toolchain.toml`. Then install the tools the checks use:

```sh
cargo install --locked just cargo-nextest cargo-deny cargo-shear cargo-llvm-cov
```

You don't need a Raspberry Pi to build Zonk or run its tests. To build the program for one, install the `gcc-aarch64-linux-gnu` package and run `just build-pi`. On Debian or Ubuntu, `just package` puts it in a package that installs it on a Pi, in `target/package`. If you change anything in `packaging/`, run `just test-package` and try the package on a real Pi.

To open the editor on your own computer, make a folder with this file in it:

```toml
# zonk.toml
port = 8080
data_folder = "data"
```

In that folder, run `cargo run --manifest-path <path to Zonk>/Cargo.toml -p zonk -- serve --config zonk.toml`, then open `http://127.0.0.1:8080`. You can build and save projects. Running them needs a Pi, and the page will say so.

To try it from another computer, add `--listen 0.0.0.0:8080`, and `--password` if it should ask people for one. `zonk help` lists everything the program can do.

## Make a change

1. Start a branch from `dev`.
2. Make one change per pull request, with its tests.
3. Run the checks below.
4. Open your pull request into `dev`, not `main`. Say what changed, why, and how you tested it.

GitHub runs the same checks, builds the program for the Raspberry Pi, and makes sure every commit is signed off. `dev` goes into `main` when a release is ready.

## Make a release

Until 1.0, a release with new features raises the middle number, such as 0.3.0 to 0.4.0, and a release with only fixes raises the last, such as 0.3.0 to 0.3.1.

1. Change `version` in the root `Cargo.toml` on `dev`, by pull request. Change the version in the README to match.
2. Merge `dev` into `main`.
3. Tag `main` with `v` and the version, and push the tag:

   ```sh
   git switch main && git pull
   git tag -a v0.3.0 -m "Zonk 0.3.0"
   git push origin v0.3.0
   ```

GitHub then checks that the tag is on `main` and matches the version, builds the package for the Pi and tests it, builds `zonk-lessons` for Windows, macOS and Linux and tries each one on the example pathway, and makes a release with all of them and their checksums in `SHA256SUMS`. `.github/workflows/lessons.yml` also runs by hand, and on a pull request that changes it. A tag that fails the check makes no release: delete it, fix the cause, and tag again.

## Check your change

```sh
just fmt
just lint
just test
just test-doc
just test-editor
just coverage
just deny
```

## Check a build on a real Pi

`zonk-pi-test` runs on your own computer and does what you would do by hand in the editor: for each check in a folder it makes a project on the Pi, runs it, compares what Zonk printed and showed, and then asks you what the part did. It stops what it started and removes its own projects, also after Ctrl+C, and never touches another project.

```sh
cargo run -p zonk-pi-test -- zonk.local checks
```

- The first word is the Pi's address, such as `zonk.local` or `192.0.2.1:8080`. The Pi must be reachable from your computer, so it needs `address = "0.0.0.0"` in its `zonk.toml`.
- If the Pi asks for a class code, put it in the `ZONK_CLASS_CODE` environment variable, or type it when asked. It isn't shown, and it is never written down.
- Answer each question with `yes`, `no` or `skip`. With `--no-questions`, only the checks that need nobody run.
- The report at the end lists each check, what Zonk said and your answer. The program ends with an error if any check did not pass.

A check is a folder in `checks/` with two files: `project.json`, which is the file that **Save to a file** gives in the editor's list of projects, or only the blocks in it, and `check.toml`, which says its name, its time limit, which part goes in which socket, what to ask, and what Zonk must print or show. `checks/3-led-blinks/check.toml` explains every key. The checks run in the order of their folders' names.

## Tests

- Every feature, block, error message and bug fix comes with tests in the same pull request.
- For a bug, write a test that fails first, then fix it.
- Test the normal case, the edges and the failures.
- Tests must pass without a Raspberry Pi. Keep logic apart from the code that touches the pins.
- The crates without hardware code build and pass their tests on Windows and macOS too, so a teacher's own computer can use them; CI checks that with `just test-anywhere`. Only `zonk-hat` and `zonk` are for Linux alone. Keep anything Unix-only, such as file modes, behind `#[cfg(unix)]`, and join paths inside a pathway with `/`.
- `just test-editor` tries the editor in a real browser. It needs Firefox and [geckodriver](https://github.com/mozilla/geckodriver/releases). To look at the pages it opens, set `ZONK_PICTURES` to a folder. The pictures are saved there as base64 text, so decode them with `base64 -d`.
- `crates/zonk-web/stored/` keeps a copy of every built-in module block, as the editor defines it, and of what it does when it runs. `just test` fails if either changes, because saved projects and lessons depend on them. If a change is meant, such as new words for a block, run `just store` and check the difference with `git diff` before committing it.
- If you changed a driver, try it on a real Pi with `zonk test` and say what you saw. If you couldn't, say so.
- Tests must run at least 90% of the lines, of the whole workspace and of each crate. `just coverage` checks both, prints a line for each crate and shows what's missing. It needs `jq`. It leaves out the three files that only work on a real Pi: `crates/zonk-hat/src/hardware.rs`, `crates/zonk-hat/src/strip/pi.rs` and `crates/zonk/src/hardware_test.rs`. Don't add empty tests to raise the number.
- Don't delete, skip or loosen a test to make the checks pass.

## Code

- Choose clear names, and give each function and type one job.
- Don't use `unwrap`, `expect`, `panic!` or indexing that can fail outside tests. Return a `ZonkError` instead.
- Don't ignore an error. Handle it, log it or pass it on.
- `unsafe` code isn't allowed. If hardware can't work without it, open an issue first.
- Fix what `just lint` reports. If it's wrong, use `#[expect(..., reason = "...")]` on the smallest piece of code.
- Delete code that nothing uses.
- Give public items a short doc comment. Other comments explain why, not what.
- Use dependencies from crates.io only, and add one only when it saves real work.
- Zonk has no Node, npm or JavaScript build step, and it must work without internet. Don't edit the files in `web/vendor/`.

## Words, colors and pictures

Read [brand/README.md](brand/README.md) before changing anything people see. The main rules:

- Error messages say what happened, then what to try, in words a 10 year old can read. Never blame the reader. Technical detail goes in the log.
- Use sentence case and no emoji.
- Never rely on color alone, and make everything people tap at least 44 pixels.
- Don't use the logos or colors of Seeed, Scratch or Raspberry Pi.

### Block samples in the user guide

The lessons show each ```` ```zonk ```` sample in `docs/user-guide.md` as real blocks, so write it with the blocks' own words. A ```` ```text ```` block stays an ordinary code block:

```zonk
when started
  forever
    if distance [D22] in [cm] < [20] then
      play note [A5] for [0.1] seconds on [D5]
    else
      turn relay [D26] [off]
```

- One block on each line. Blocks under an event, or inside a block such as "forever", go two spaces further in. "else" and each "else if" line up with their "if", and each "case" and "default" with its "switch". A switch in a sample has at most 8 cases.
- Put each slot in square or round brackets, and a string in quotes: `print ["Pressed " + ((presses as a string) + " times")]`. A block inside a slot can skip its brackets when there is only one way to read it.
- `just test` checks that every sample reads as blocks the engine can run, and says which line doesn't.

### Parts of the editor in the user guide

Write the name of a button or other part in bold, with the words on it: **ZONK!**, **Keep open**, **Make a function**. In the lessons, a bold name that `web/editor/pointer.js` knows becomes a button that puts a ring around the part. Add a new part to the list there, and `just test-editor` checks that the guide names it and that it can be found.

## Keep private things out

Everything here is public, including old commits. Never commit passwords, keys, private network addresses, or anything about a student or a school. Check screenshots and logs too.

If you find a security problem, don't open a public issue. [Report it privately](https://github.com/optechadam/Zonk/security/advisories/new) instead.

## Sign off your commits

Every commit needs a sign-off, which says you agree to the [Developer Certificate of Origin](https://developercertificate.org): you wrote the change, or you have the right to submit it under this project's license. Add it with:

```sh
git commit -s
```

The sign-off uses the name and email address from your git settings, and both become public. You can use your GitHub username and the [private email address GitHub gives you](https://docs.github.com/en/account-and-profile/setting-up-and-managing-your-personal-account-on-github/managing-email-preferences/setting-your-commit-email-address).

## License

Code you contribute is under the [GNU AGPL, version 3 or later](LICENSE). Lessons and guides are under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
