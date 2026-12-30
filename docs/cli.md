# Command line reference

Run `polose --help` for the installed version

| option | behavior |
| --- | --- |
| `FILE` | read a Java file or class or saved javap output |
| `-` | read UTF-8 text from stdin |
| no file | preview the built in Parcel example |
| `--out PATH` | create a new output file |
| `--stdout` | emit plain text to stdout |
| `--tree` | show numbered lines and nesting guides |
| `--lines START:END` | preview an inclusive range with tree mode |
| `--indent N` | use 1 to 8 spaces per level |
| `--check` | compare Java formatting without writing |
| `--recursive` | descend into directories while formatting Java files |
| `--bytecode` | interpret any text input as saved javap output |
| `--method NAME` | select a method name or full signature |
| `--list-methods` | print concrete method signatures |
| `--dot` | emit a Graphviz diagram |
| `--javap PATH` | choose the JDK disassembler executable |
| `--color MODE` | choose auto or always or never |
| `--quiet` | suppress progress messages |
| `--version` | print the installed version |
| `--diff` | print a unified Java patch without writing |
| `--line-ending MODE` | preserve or normalize LF or CRLF |
| `--exclude NAME` | skip an exact name during batch traversal |
| `--config FILE` | load JSON defaults while keeping explicit CLI overrides |
| `--labels` | list decompiler labels and formatted line numbers |
| `--json` | emit a structured report |
| `--class-info` | inspect class identity and version directly in Rust |
| `--list-classes` | list base classes from a JAR |
| `--class NAME` | choose a JAR class to inspect |
| `--describe DESCRIPTOR` | decode a JVM field or method descriptor |
| `--references` | list javap symbols with instruction offsets |
| `--jar-info` | summarize packages and entry sizes |
| `--jar-version N` | select an exact versioned class for class info |
| `--api` | show public or protected members in class info |
| `--member NAME` | select members by name or name and descriptor |

## Files

Java input accepts UTF-8 and BOM-marked UTF-16 in either byte order
UTF-8 byte order marks are removed
Output is UTF-8 and the existing line ending convention is retained for source
Use `--line-ending lf` or `--line-ending crlf` to choose a convention

Directories process only Java files
Generated files containing `.polose.` in the name are excluded
Directory traversal does not follow symbolic links

## Status

| exit code | meaning |
| --- | --- |
| 0 | operation succeeded |
| 1 | check found formatting differences |
| 2 | command or input or output error |

A batch continues after an individual failure and returns 2 if any file failed
A batch check returns 1 if it found differences and no file failed
Diff mode also returns 1 when it finds changes

## Output

Progress goes to stderr
Source or listing output goes to stdout when requested
Terminal previews escape control characters visibly
Plain stdout preserves the source content

Output names default to `Example.polose.java` for source and `Example.polose.txt` for bytecode
DOT output defaults to `Example.polose.dot`
Existing output files are preserved
Each output is staged in a temporary sibling file before publication
Choose a fresh name with `--out` to produce another copy

## Packages

The package workflow builds Windows and Linux archives on demand
Open the Actions tab and run the package workflow
Download the artifact for the platform after the job succeeds
The archives include the executable and documentation
A JDK is needed for bytecode disassembly
Class header reports and JAR class lists work without Java

## Configuration

```json
{
  "indent": 4,
  "line_ending": "preserve",
  "color": "auto",
  "exclude": ["build", "generated"]
}
```

```sh
polose src --recursive --config examples/polose.json
```

Explicit command line options override values from the configuration
Exclusions from the configuration apply only to directory input
Unknown settings are rejected
