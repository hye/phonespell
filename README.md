phonewords
==========

Rust program to find words that can be spelled with a phone number.


Note:
-----
Base code from https://github.com/welbornprod/phonewords

wordslist from https://github.com/allenluce/spellaphone

Command line help:
------------------

```
PhoneWords v. 1.0.1

    Usage:
        phonewords -h | -v
        phonewords <number> [options]

    Options:
        number                  : Phone number to check.
        -h,--help               : Show this message.
        -q,--quiet              : Only print results.
        -v,--version            : Show version and exit.
        -p,--prefer-extra       : Show results containing extra words at the top.
        -c,--count <count>      : Show only top <count> results with different structures.

    Configuration:
        Place a 'phonewords.yaml' file next to the executable to configure:
          banned_words  : List of words to exclude from results.
          extra_words   : List of extra words to check (added to dictionary).

    Environment Variables:
        PHONEWORDS_BANNED_WORDS : Comma-separated words to ban (merged with config).
        PHONEWORDS_EXTRA_WORDS  : Comma-separated words to add (merged with config).

    Exit status is 1 on error, 2 if no matches were found, and 0 on success.
```


Build Instructions:
-------------------

Clone this repo:
```
git clone https://github.com/welbornprod/phonewords.git
```

Build with make:
```
make
```

This will ensure the words file is symlinked in the build directory, and
build the project using `cargo`.

Running the executable:
-----------------------

Once the project is built, there are two ways to run this.

You can just run the executable that `cargo` builds, located in
`./target/release` for release builds.
```
./target/release/phonewords --help
```

The debug build will be located in `./target/debug`.
```
./target/debug/phonewords --help
```

You can also use `cargo`, which will build the project if it is not already
built.
```
cargo run --release -- [PHONEWORDS_ARGS...]
```

Using `--release` is important, because `cargo` builds a debug version by
default and it's much slower.

#### Words File:

The `phonewords` executable expects to find a words file in the same
directory.
This file is included in the repo, but needs to be symlinked to the
debug/release build directories.

If you ran `make` then this was already done for you.

```
# Release builds (recommended)
ln -s "$PWD/words" "$PWD/target/release/words"
# Debug builds
ln -s "$PWD/words" "$PWD/target/debug/words"
```

