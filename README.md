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

1. Download `imperia-v1.0.0-linux-x86_64.tar.gz` and its `.sha256` file from the
   [latest release](https://github.com/khaledimadkour/imperia/releases/latest).
2. Verify the download:
   ```sh
   sha256sum -c imperia-v1.0.0-linux-x86_64.tar.gz.sha256
   ```
3. Extract the archive and place `iimper` on your `PATH`:
   ```sh
   tar -xzf imperia-v1.0.0-linux-x86_64.tar.gz
   mkdir -p ~/.local/bin
   mv imperia-v1.0.0-linux-x86_64/iimper ~/.local/bin/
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
iimper --help
iimper --version
```

With no arguments, `iimper` starts a REPL. Passing a script runs it.
`-h`/`--help` prints usage and `-V`/`--version` prints the interpreter version.

Exit codes follow `sysexits`: `64` for usage errors, `65` for compile or parse
errors, `66` for file errors, and `70` for runtime errors.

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
- [ ] Standard library
- [ ] Compiler
 
## License
 
MIT — see [LICENSE](LICENSE).
