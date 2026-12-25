# Learn Kakoi

Start with a program whose type determines what happens at midnight.

## Prepare the compiler

On Linux or macOS, install the latest published stable release with the [public installer](/Kakoi/install.sh):

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
kakoi doctor
```

This selects the host architecture and Linux libc automatically. The compiler still needs LLVM 19 and a native linker; `kakoi doctor` checks them. For a fixed release, rollback, removal, and alternate installation path, see the [native installation guide](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/native_distribution.md#public-linux-and-macos-installer). To build from source instead, follow the [source installation guide](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md#install-from-source). The Windows MSI is planned for compiler v0.3.0.

## Next step

Open **First program** in the chapter list to check and run the clock. For a longer walkthrough, see the [English guide](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/guide.md).
