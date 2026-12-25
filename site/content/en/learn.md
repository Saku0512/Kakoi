# Learn Kakoi

Start with a program whose type determines what happens at midnight. The steps below use the repository's source installation and examples; they do not require an unpublished installer.

## Prepare the compiler

Follow the [source installation guide](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md#install-from-source). It lists Rust, LLVM and linker prerequisites. In a checkout of this repository, run:

```sh
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
kakoi doctor
```

The installer for the latest stable release and the Windows MSI are planned for compiler v0.3.0. Until they are published, use the [release list](https://github.com/Saku0512/Kakoi/releases) to choose an available build.

## Next step

Open **First program** in the chapter list to check and run the clock. For a longer walkthrough, see the [English guide](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/guide.md).
