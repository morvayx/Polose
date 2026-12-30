<p align="center"><img src="docs/owl.svg" width="128" alt="Polose pixel owl"></p>
<h1 align="center">Polose</h1>
<p align="center">java is genuinely beautiful</p>

Format Java listings and follow JVM bytecode from the terminal

```text
    1  public final class Parcel {
    2  │   static int postage(int grams, boolean express) {
    3  │   │   if (grams <= 0) {
    4  │   │   │   return 0;
    5  │   │   }
```

## Build

Install Rust and run

```sh
cargo build --release --locked
cargo run --release -- --help
```

The executable is `target/release/polose` or `target/release/polose.exe` on Windows
`cargo install --path . --locked` installs it on your command search path
The [command reference](docs/cli.md) covers inputs and exit codes
The package workflow in Actions builds downloadable Windows and Linux archives

## Java

```sh
polose Example.java
polose Example.java --tree
polose Example.java --indent 2 --out readable.java
polose Example.java --stdout
polose readable.java --check
polose Example.java --diff
polose src --recursive
```

The first command creates `Example.polose.java` beside the input
Existing files are preserved including the original
Output is completed in a temporary sibling file before the destination is created
Choose a fresh output name to format again
`--line-ending lf` or `--line-ending crlf` explicitly normalizes source newlines
The default preserves the input convention

`--config examples/polose.json` reads project formatting preferences
Command line choices override the configuration
Unknown settings and invalid values are reported before files are processed

Directory mode reads Java files in sorted order
Use `--recursive` to include nested directories
Repeat `--exclude NAME` to skip exact file or directory names such as build or generated
Generated `.polose.java` files and symlinks are skipped
Each file gets its own sibling output and a failure does not stop the remaining files

`--tree` prints line numbers and nesting guides without creating a file
Color previews distinguish Java keywords and numbers and literals and comments
`--diff` prints a unified patch without writing and exits with 1 when formatting differs
`--tree --lines 40:80` limits the preview while retaining formatted line numbers
`--stdout` emits plain source for pipes and sends progress to stderr
`--quiet` hides progress and `NO_COLOR` disables terminal colors
`--color always` forces blue logs and guides even in a captured terminal
`--color never` disables styling and `--stdout` always stays plain source

The formatter handles incomplete decompiler listings including `block128` and `lbl54`
`--labels` prints label names with formatted line numbers while ignoring comments and literals
Combine it with `--json` to obtain an array of line and label pairs
Unmatched braces are reported and retained
Layout changes preserve statements including unreachable statements
Missing code and encrypted strings are left intact

## Bytecode

Install a JDK with `javac` and `javap` then compile the included example

`polose Example.class --class-info` reads version and identity directly in Rust without a JDK
Add `--json` for a structured header report
This header inspection does not verify the whole class
Field and method names and raw descriptors are included with their access flags and attribute names
`polose --describe '(IZ)I'` explains a descriptor as `(int, boolean) -> int`
Class metadata also includes readable field and method types
Access flag names are decoded in their class or field or method context
`--class-info --api` limits members to public or protected visibility
`--class-info --member postage` selects members by name
Add a raw descriptor as in `--member 'postage:(IZ)I'` to distinguish overloads

```sh
javac -g -d examples examples/Parcel.java
polose examples/Parcel.class --method stamps --stdout
```

```text
static int stamps(int);
  B0000  ·  line 24
       0  iconst_0
       1  istore_1
          next → B0002
  B0002  ·  line 25
       2  iload_0
       3  ifle → B0015
          otherwise → B0006
  B0006  ·  line 26
       6  iinc  1, 1
       9  iinc  0, -75
      12  goto → B0002
  B0015  ·  line 29
      15  iload_1
      16  ireturn
```

`ifle` takes the branch when the remaining amount is zero or negative
The other path increments the count and subtracts 75
`goto` returns to the condition at offset 2
The [walkthrough](docs/bytecode.md) explains offsets and source lines

Polose invokes `javap` to disassemble class files and never runs the class
`--javap` selects an explicit executable when multiple JDKs are installed
Saved listings work without a JDK

```sh
javap -p -c -l examples/Parcel.class > Parcel.javap
polose Parcel.javap --method route --stdout
polose Parcel.javap --method stamps --dot --out stamps.dot
```

Method names select all matching overloads
`--list-methods` prints every concrete method signature
Pass a full signature including its semicolon to `--method` to select one overload
Class output is saved as `Parcel.polose.txt` by default
Exception handler edges are shown separately
Catch types are retained in text and graph labels and JSON exception ranges
The reader presents bytecode blocks without reconstructing Java source
`--json` emits source statistics or structured bytecode with offsets and branch targets
`--references` lists symbolic method and field references with their instruction offsets
Reference reports preserve the names printed by javap without resolving classes

## JAR files

```sh
polose app.jar --list-classes
polose app.jar --class com.example.Main --list-methods
polose app.jar --class com.example.Main --method run --stdout
```

Class discovery reads archive names without extracting files or needing a JDK
Inspecting a selected class uses `javap` and does not execute its code
`--class NAME --class-info` inspects the class directly in Rust without a JDK
In-memory JAR class inspection accepts entries up to 64 MiB
Versioned classes under `META-INF` are excluded from the base class list
`--jar-info` summarizes packages and compressed and uncompressed entry sizes
Version directory numbers are reported separately without assuming that the manifest enables them
`--class NAME --class-info --jar-version 17` inspects that exact versioned entry
This explicit selection does not simulate the JVM manifest or fallback rules

`--dot` exports Graphviz text with one cluster per method
Nodes contain instructions and edges show branch conditions and switch keys
Use `dot -Tsvg stamps.dot -o stamps.svg` if Graphviz is installed

## Check

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
```

Exit codes are 0 for success and 1 when `--check` finds a difference
Input errors use exit code 2

## Source

| part | code | history |
| --- | --- | --- |
| java layout | [source](src/source.rs) | [polose 8280e56](https://github.com/morvayx/Polose/commit/8280e56) |
| bytecode blocks | [bytecode](src/bytecode.rs) | [polose 5477053](https://github.com/morvayx/Polose/commit/5477053) |
| command line | [main](src/main.rs) | [commits](https://github.com/morvayx/Polose/commits/main/) |

The pixel owl is an original project mascot
