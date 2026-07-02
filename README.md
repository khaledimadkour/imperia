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
- [ ] Lexer
- [ ] Parser
- [ ] Type checker
- [ ] Tree-walk interpreter
- [ ] Standard library
- [ ] Compiler
 
## License
 
MIT — see [LICENSE](LICENSE).
