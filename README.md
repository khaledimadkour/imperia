## The Imperia Programming Language

Imperia, the programming language of elegance, majesty, simplicity and readability.

> *"Code is law."*

## About
Imperia is a statically-typed, general-purpose programming language built around one idea: that code should be a pleasure to read. Most
languages optimize for brevity at the cost of clarity, or clarity at the cost of expressiveness. Imperia tries to find a more elegant balance.

To be honest, Imperia was born from my own frustration. Python's significant whitespace, Java's (at least before 25) boilerplate, Rust's excessive strictness (especially the Options and Results), C++'s 
lack of clarity; each programming language is brilliant, yet I feel that something more could be done to make the programming process easier.
Imperia is an attempt at that, while shining in its own way with its own character.

Imperia code is read like Law, or a Royal Decree - a structured, purposeful, useful, elegant (and a bit playful) prose.

This is currently a personal learning project. Contributions are not open yet, but feedback and discussion are very welcome via Issues.

## Installation

Prebuilt binaries are available on the
[Releases](https://github.com/khaledimadkour/imperia/releases) page.

### Linux (x86_64)

1. Download `imperia-v1.3.0-linux-x86_64.tar.gz` and its `.sha256` file from the
   [latest release](https://github.com/khaledimadkour/imperia/releases/latest).
2. Verify the download:
   ```sh
   sha256sum -c imperia-v1.3.0-linux-x86_64.tar.gz.sha256
   ```
3. Extract the archive and place `iimper` on your `PATH`:
   ```sh
   tar -xzf imperia-v1.3.0-linux-x86_64.tar.gz
   mkdir -p ~/.local/bin
   mv imperia-v1.3.0-linux-x86_64/iimper ~/.local/bin/
   ```
   Make sure `~/.local/bin` is on your `PATH`.
4. Run a script (the archive includes an `examples/` directory):
   ```sh
   iimper examples/basics.impr
   ```

### Build from source

Requires a recent stable Rust toolchain.

```sh
git clone https://github.com/khaledimadkour/imperia.git
cd imperia
cargo build --release --workspace
./target/release/iimper iimper/examples/basics.impr
```

Or install the binary directly with Cargo:

```sh
cargo install --git https://github.com/khaledimadkour/imperia iimper
```

### Other platforms

Only Linux x86_64 binaries are provided for now. Windows and macOS users can
build from source as shown above.

## Command Line

```sh
iimper [script]
iimper --plugin <path> [script]
iimper --help
iimper --version
```

With no arguments, `iimper` starts a REPL. Passing a script runs it.
`-h`/`--help` prints usage and `-V`/`--version` prints the interpreter version.
`--plugin <path>` loads a native plugin library (or every plugin library in a
directory) before running; it may be repeated.

Exit codes follow `sysexits`: `64` for usage errors, `65` for compile or parse
errors, `66` for file errors, and `70` for runtime or plugin errors.

## Native Plugins

Native plugins are trusted shared libraries that register an Imperia native
module. They run
in-process with the same privileges as `iimper`; only load plugins you trust.

### Loading and discovery

- `--plugin <path>` eagerly loads a library or directory. `--plugin=<path>` and
  repeated flags are accepted.
- `IMPERIA_PLUGIN_PATH` lists additional directories (or library files),
  separated by the platform path separator (`:` on Linux).
- The standard user plugin directory is
  `$XDG_DATA_HOME/imperia/plugins`, or `~/.local/share/imperia/plugins` when
  `XDG_DATA_HOME` is unset. `~/.local/share/iimper/plugins` is also checked.
- The script's directory (and its `plugins/` subdirectory), the current working
  directory, and `IMPERIA_PATH` directories are searched lazily as well.

Implicit roots are searched only when a script invokes a module that has no
registered native module and no matching `.impr` library file. Built-in and
explicitly registered modules always take precedence.

### Naming and packaging convention

Build a plugin as a Rust `cdylib` whose library name follows
`iimper_<module_lowercase>_plugin` (Cargo emits `libiimper_<module_lowercase>_plugin.so`
on Linux):

```toml
[lib]
name = "iimper_example_plugin"
crate-type = ["cdylib"]

[dependencies]
iimper = "1.2"
```

Install the resulting shared library into
`~/.local/share/imperia/plugins/` (or pass it with `--plugin` or
`IMPERIA_PLUGIN_PATH`). Discovery also inspects the descriptor name of
`libiimper_*_plugin`/`*_plugin` libraries, so a plugin named
`libiimper_example_plugin.so` can expose the module `DynamicExample` even if its
filename does not use the module's exact lowercase spelling.

The `plugins/example` crate in this repository is a complete reference plugin:
it exports `imperia_plugin_v1`, registers native functions, round-trips
`Foreign` handles, invokes script callables, and exercises persistent handles.

### ABI v1

Plugins export `imperia_plugin_v1` returning a static
`iimper::plugin_abi::PluginDescriptor`. The descriptor declares its ABI version,
record size, root module name, and registration callback. ABI v1 is additive:
new fields are appended to `HostApi` and `PluginDescriptor`, and each record's
`struct_size` lets old plugins and newer hosts agree on which fields are
present. The host accepts descriptors at least as large as the base v1 layout
and rejects smaller records or unsupported `abi_version` values.

Opaque host handles are persistent across calls of the same plugin and are
released explicitly through the optional `release_handle` host extension or
when the plugin/session is dropped. Host call errors and plugin failures retain
the script's source location as structured diagnostics; when a plugin calls
back into Imperia, an error from the callback keeps its original callback
location. Embedded hosts can use `Imperia::load_native_plugin`,
`Imperia::add_plugin_root`, and `Imperia::register_native_module` directly.

## A Refined Taste of Imperia

```imperia
Program Greeter;
 
Class Person(Public name: Str, Public age: Int) {
    Pure Func greet(Self): Str {
        `Hello, my name is ${Self.name} and I am ${Self.age} years old.`
    }
}
 
Func main(): Void {
    Let alice = Person { name: "Alice", age: 30 };
    Proclaim alice.greet();
}
```
 
```imperia
Invoke math;

// Pattern matching with Case, When, and Otherwise
Func describe(n: Int): Str {
    Case (math.sqrt(n)) {
        When (0): { "Nothing" }
        When (1): { "One" }
        Otherwise { `Many: ${n}` }
    }
}
```

```imperia
// Machihatto inherits Coffee and Icecreamable
Class Machihatto: Coffee, Icecreamable (
	flavour: Flavour
) {
	
	Public Func icecream() {
		Self.turnToIce();
	}
}

Trait Icecreamable {
	Func turnToIce() {
		Self.temperature -= 20;
		Proclaim "Icecream is ready!";
	}
}

Enum Flavour {
    Strawberry,
    Caramel,
    Other(Str)
}
```

## Standard Library

Built-in types expose methods with ordinary method syntax:

```imperia
Func main(): Void {
    Let greeting: Str = "  Hello, World  ".trim().lower();
    Let items: [Int] = [1, 2, 3];
    items.push(4);
    Let point = (3, 4);
    Let scores: Map<Str, Int> = Map();
    scores.set("Ada", 10);
    Proclaim greeting;
    Proclaim items.join("-");
    Proclaim point.len();
    Proclaim scores.get("Ada");
}
```

Read-only methods are `Pure`; mutating methods are `Impure` and cannot be
called from a `Pure Func` (this is reported as a compile-time error).

### `Str`

`len(): Int`, `is_empty(): Bool`, `trim(): Str`, `trim_start(): Str`,
`trim_end(): Str`, `upper(): Str`, `lower(): Str`, `contains(text: Str): Bool`,
`starts_with(text: Str): Bool`, `ends_with(text: Str): Bool`,
`replace(from: Str, to: Str): Str`, `split(separator: Str): [Str]`,
`index_of(text: Str): Int` (character index, or `-1` if absent),
`repeat(count: Int): Str`, `chars(): [Char]`.

### Arrays `[T]`

`len(): Int`, `is_empty(): Bool`, `contains(value: T): Bool`,
`index_of(value: T): Int` (`-1` if absent), `join(separator: Str): Str`,
`push(value: T): Void`, `pop(): T`, `reverse(): Void`,
`remove(index: Int): T`, `clear(): Void`.

`pop()` on an empty array and out-of-range `remove(index)` are runtime errors.

### Tuples

`len(): Int`, `is_empty(): Bool`.

### Maps `Map<K, V>`

`Map()` constructs an empty map. The type arguments come from the declaration
or expected return type, for example
`Let scores: Map<Str, Int> = Map();`.

Methods: `len(): Int`, `is_empty(): Bool`, `get(key: K): V`,
`get_or(key: K, default: V): V`, `contains_key(key: K): Bool`,
`keys(): [K]`, `values(): [V]`, `entries(): [(K, V)]`, `set(key: K, value: V): Void`,
`remove(key: K): V`, `clear(): Void`.

Maps iterate in insertion order and display as `{key: value, ...}`.
`get` and `remove` raise a runtime error when the key is absent; use
`contains_key` or `get_or` to handle missing keys. Equality is structural and
order-insensitive. `Map` values cannot be iterated directly with `For`; iterate
`keys()`, `values()`, or `entries()` instead. Casts such as
`map As Map<Str, Str>` convert each key and value.

## Design Philosophy
 
- **Clarity over cleverness.** If two forms are equally expressive, prefer the one a reader understands immediately.
- **Balance between wordiness and symbolism.** `And`, `Or`, `Not` instead of `&&`, `||`, `!`, but `:` over `Inherits`, `a..b` over `range(a, b)`.
- **No usefulness sacrificed.** Imperia gives programmers a choice on writing their code, and does not force them beyond what is reasonable, it preserves use without compromising beauty.
- **Explicit is dignified.** Imperia doesn't hide what your code is doing behind too much magic.
 
## Current Status
 
Imperia is in early design and implementation. Here is the roadmap:
 
- [x] Grammar designed
- [x] Lexer
- [x] Parser
- [x] Type checker
- [x] Tree-walk interpreter
- [x] Standard library
- [x] Native plugins, discovery, and ABI
- [ ] Compiler
 
## License
 
MIT — see [LICENSE](LICENSE).
