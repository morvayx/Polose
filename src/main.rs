mod archive;
mod bytecode;
mod classfile;
mod config;
mod descriptor;
mod highlight;
mod input;
mod labels;
mod output;
mod source;

use anyhow::{Context, Result};
use clap::{CommandFactory, FromArgMatches, Parser, ValueEnum};
use std::{
    fs,
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

#[derive(Clone, Copy, Default, ValueEnum)]
enum Color {
    #[default]
    Auto,
    Always,
    Never,
}
static COLOR: OnceLock<Color> = OnceLock::new();

#[derive(Clone, Copy, Default, PartialEq, ValueEnum)]
enum LineEnding {
    #[default]
    Preserve,
    Lf,
    Crlf,
}

/// Format Java source and display JVM bytecode in labeled blocks.
#[derive(Parser, Clone)]
#[command(version, name = "polose")]
struct Args {
    /// File to read, or - for standard input. Omit to try Parcel.java.
    file: Option<PathBuf>,

    /// Explain a JVM descriptor without reading a class file.
    #[arg(long,conflicts_with_all=["file","out","stdout","tree","check","diff","dot","list_methods","list_classes","class_info","labels","method","class_name"])]
    describe: Option<String>,

    /// Read formatting defaults from a JSON configuration file.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Also format Java files in subdirectories without following symlinks.
    #[arg(short, long, requires = "file")]
    recursive: bool,

    /// Skip this exact file or directory name during batch traversal.
    #[arg(long="exclude",requires="file",value_parser=parse_exclusion)]
    exclusions: Vec<String>,

    /// Save to a new file instead of the default sibling copy.
    #[arg(short, long, conflicts_with_all=["stdout","tree","check"])]
    out: Option<PathBuf>,

    /// Send plain text to stdout for piping.
    #[arg(long, conflicts_with_all=["tree","check"])]
    stdout: bool,

    /// Preview numbered lines and indentation guides without writing a file.
    #[arg(short, long, conflicts_with = "check")]
    tree: bool,

    /// Preview an inclusive range of formatted line numbers such as 40:80.
    #[arg(long, requires="tree", value_parser=parse_lines)]
    lines: Option<(usize, usize)>,

    /// Exit with status 1 if the file would change.
    #[arg(long)]
    check: bool,

    /// Print a unified Java diff without writing an output file.
    #[arg(long, conflicts_with_all=["out","stdout","tree","check","dot","list_methods"])]
    diff: bool,

    /// Spaces per indentation level.
    #[arg(short, long, default_value_t=4, value_parser=clap::value_parser!(u8).range(1..=8))]
    indent: u8,

    /// Keep the source convention or normalize to LF or CRLF.
    #[arg(long,value_enum,default_value_t=LineEnding::Preserve)]
    line_ending: LineEnding,

    /// Select one method by name in .class or .javap input.
    #[arg(short, long)]
    method: Option<String>,

    /// Parse saved javap output from any file or standard input.
    #[arg(long)]
    bytecode: bool,

    /// Export bytecode blocks and branch edges as Graphviz DOT.
    #[arg(long,conflicts_with_all=["tree","check"])]
    dot: bool,

    /// Print method signatures without instruction bodies.
    #[arg(long, conflicts_with_all=["dot","tree","check"])]
    list_methods: bool,

    /// Use this javap executable instead of searching PATH.
    #[arg(long)]
    javap: Option<PathBuf>,

    /// Select a fully qualified class inside a JAR.
    #[arg(long = "class")]
    class_name: Option<String>,

    /// List base classes inside a JAR without extracting or executing them.
    #[arg(long, conflicts_with_all=["out","stdout","tree","check","diff","dot","method","list_methods","class_name"])]
    list_classes: bool,

    /// Summarize JAR packages and entry sizes without extracting files.
    #[arg(long,conflicts_with_all=["out","stdout","tree","check","diff","dot","list_methods","list_classes","class_info","labels","method","class_name","references"])]
    jar_info: bool,

    /// Read class version and identity without requiring a JDK.
    #[arg(long,conflicts_with_all=["out","stdout","tree","check","diff","dot","list_methods","list_classes","method"])]
    class_info: bool,

    /// Inspect the exact META-INF version entry in JAR class info.
    #[arg(long,requires_all=["class_info","class_name"],value_parser=clap::value_parser!(u16).range(9..))]
    jar_version: Option<u16>,

    /// Show only public or protected members in class info.
    #[arg(long, requires = "class_info")]
    api: bool,

    /// Select a member name or NAME:DESCRIPTOR in class info.
    #[arg(long, requires = "class_info")]
    member: Option<String>,

    /// List decompiler labels and their formatted line numbers.
    #[arg(long,conflicts_with_all=["out","stdout","tree","check","diff","dot","list_methods","list_classes","class_info"])]
    labels: bool,

    /// List symbolic method and field references found by javap.
    #[arg(long,conflicts_with_all=["out","stdout","tree","check","diff","dot","list_methods","list_classes","class_info","labels"])]
    references: bool,

    /// Emit a structured Java or bytecode report to stdout.
    #[arg(long,conflicts_with_all=["out","stdout","tree","check","diff","dot","list_methods","list_classes"])]
    json: bool,

    /// Suppress progress messages.
    #[arg(short, long)]
    quiet: bool,

    /// Control blue progress labels and preview guides.
    #[arg(long, value_enum, default_value_t=Color::Auto)]
    color: Color,
}

fn output_path(path: &Path, bytecode: bool) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_os_string();
    name.push(".polose.");
    name.push(if bytecode {
        "txt".as_ref()
    } else {
        path.extension().unwrap_or("txt".as_ref())
    });
    path.with_file_name(name)
}

fn color(terminal: bool) -> bool {
    match COLOR.get().copied().unwrap_or_default() {
        Color::Always => true,
        Color::Never => false,
        Color::Auto => terminal && std::env::var_os("NO_COLOR").is_none(),
    }
}

fn visible_text(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() && c != '\t' {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

fn log(label: &str, message: impl std::fmt::Display) {
    let message = visible_text(&message.to_string());
    if color(io::stderr().is_terminal()) {
        eprintln!("\x1b[1;94m{label:>8}\x1b[0m  {message}");
    } else {
        eprintln!("{label:>8}  {message}");
    }
}

fn parse_lines(value: &str) -> std::result::Result<(usize, usize), String> {
    let parse = || {
        let (start, end) = value.split_once(':')?;
        let (start, end) = (start.parse::<usize>().ok()?, end.parse::<usize>().ok()?);
        (start > 0 && start <= end).then_some((start, end))
    };
    parse().ok_or_else(|| "use START:END with positive increasing line numbers".into())
}

fn parse_exclusion(value: &str) -> std::result::Result<String, String> {
    if value.is_empty() || matches!(value, "." | "..") || value.contains(['/', '\\']) {
        Err("exclude an exact file or directory name without path separators".into())
    } else {
        Ok(value.into())
    }
}

fn preview(text: &str, width: usize, range: Option<(usize, usize)>) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let (blue, reset) = if color(out.is_terminal()) {
        ("\x1b[94m", "\x1b[0m")
    } else {
        ("", "")
    };
    let guide = format!("│{:gap$}", "", gap = width - 1);
    let mut highlighter = highlight::Highlighter::default();
    for (i, line) in text.lines().enumerate() {
        let depth = line.bytes().take_while(|&c| c == b' ').count() / width;
        let painted = highlighter.paint(
            &visible_text(&line[depth * width..]),
            color(out.is_terminal()),
        );
        if range.is_some_and(|(start, end)| i + 1 < start || i + 1 > end) {
            continue;
        }
        writeln!(
            out,
            "{blue}{:>5}  {}{reset}{}",
            i + 1,
            guide.repeat(depth),
            painted
        )?;
    }
    Ok(())
}

fn run(args: Args) -> Result<bool> {
    if let Some(text) = args.describe.as_deref() {
        let readable = descriptor::describe(text)?;
        if args.json {
            writeln!(
                io::stdout().lock(),
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"descriptor":text,"type":readable})
                )?
            )?;
        } else {
            writeln!(io::stdout().lock(), "{}", visible_text(&readable))?;
        }
        return Ok(true);
    }
    if let Some(path) = args.file.as_deref().filter(|p| p.is_dir()) {
        return run_directory(path, &args);
    }
    if args.recursive || !args.exclusions.is_empty() {
        anyhow::bail!("--recursive and --exclude require a directory");
    }
    let start = Instant::now();
    let path = args.file.as_deref().filter(|p| *p != Path::new("-"));
    let width = usize::from(args.indent);
    let extension = path
        .and_then(Path::extension)
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let class = extension.eq_ignore_ascii_case("class");
    let jar = extension.eq_ignore_ascii_case("jar");
    if args.jar_version.is_some() && !jar {
        anyhow::bail!("--jar-version requires a JAR file");
    }
    if args.jar_info {
        let file = path
            .filter(|_| jar)
            .context("--jar-info requires a JAR file")?;
        let info = archive::summary(file)?;
        if args.json {
            writeln!(
                io::stdout().lock(),
                "{}",
                serde_json::to_string_pretty(&info)?
            )?;
        } else {
            writeln!(io::stdout().lock(),"files {}\nbase classes {}\ncompressed bytes {}\nuncompressed bytes {}\nmanifest {}",info["files"],info["base_classes"],info["compressed_bytes"],info["uncompressed_bytes"],info["has_manifest"])?;
            for package in info["packages"].as_array().unwrap() {
                writeln!(
                    io::stdout().lock(),
                    "  package {}",
                    visible_text(package.as_str().unwrap())
                )?;
            }
        }
        return Ok(true);
    }
    if args.class_info {
        let file = path.context("--class-info requires a class or JAR file")?;
        let bytes = if jar {
            let name = args
                .class_name
                .as_deref()
                .context("select a JAR class with --class")?;
            archive::read_class(file, name, args.jar_version)?
        } else if class {
            fs::read(file)?
        } else {
            anyhow::bail!("--class-info requires a class or JAR file");
        };
        let mut info = classfile::inspect(&bytes)?;
        if args.api {
            for key in ["fields", "methods"] {
                info[key]
                    .as_array_mut()
                    .unwrap()
                    .retain(|member| member["access_flags"].as_u64().unwrap() & 5 != 0);
            }
        }
        if let Some(pattern) = args.member.as_deref() {
            let (name, descriptor) = pattern
                .split_once(':')
                .map(|(a, b)| (a, Some(b)))
                .unwrap_or((pattern, None));
            if name.is_empty() {
                anyhow::bail!("member name cannot be empty");
            }
            for key in ["fields", "methods"] {
                info[key].as_array_mut().unwrap().retain(|member| {
                    member["name"] == name && descriptor.is_none_or(|d| member["descriptor"] == d)
                });
            }
            if info["fields"].as_array().unwrap().is_empty()
                && info["methods"].as_array().unwrap().is_empty()
            {
                anyhow::bail!("no matching visible member {pattern}");
            }
        }
        if args.json {
            writeln!(
                io::stdout().lock(),
                "{}",
                serde_json::to_string_pretty(&info)?
            )?;
        } else {
            writeln!(
                io::stdout().lock(),
                "{}\n  version {}.{}\n  superclass {}\n  flags 0x{:04x}",
                visible_text(info["name"].as_str().unwrap()),
                info["major"],
                info["minor"],
                info["super"].as_str().unwrap_or("none"),
                info["access_flags"].as_u64().unwrap()
            )?;
            for interface in info["interfaces"].as_array().unwrap() {
                writeln!(
                    io::stdout().lock(),
                    "  implements {}",
                    visible_text(interface.as_str().unwrap())
                )?;
            }
            for key in ["fields", "methods"] {
                writeln!(
                    io::stdout().lock(),
                    "  {key} {}",
                    info[key].as_array().unwrap().len()
                )?;
                for member in info[key].as_array().unwrap() {
                    writeln!(
                        io::stdout().lock(),
                        "    {} {}  {}",
                        member["modifiers"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|v| v.as_str().unwrap())
                            .collect::<Vec<_>>()
                            .join(" "),
                        visible_text(member["name"].as_str().unwrap()),
                        visible_text(member["type"].as_str().unwrap())
                    )?;
                }
            }
        }
        return Ok(true);
    }
    if args.list_classes || args.class_name.is_some() || jar {
        let jar_path = path
            .filter(|_| jar)
            .context("--class and --list-classes require a JAR file")?;
        let classes = archive::classes(jar_path)?;
        if args.list_classes {
            for name in classes {
                writeln!(io::stdout().lock(), "{name}")?;
            }
            return Ok(true);
        }
        let name = args
            .class_name
            .as_deref()
            .context("select a class with --class or use --list-classes")?;
        if name.starts_with('-') || !classes.iter().any(|s| s == name) {
            anyhow::bail!("class {name} is not present in this JAR");
        }
    }
    let bytecode = class || jar || args.bytecode || extension.eq_ignore_ascii_case("javap");
    if bytecode && args.labels {
        anyhow::bail!("--labels is for Java or decompiler source");
    }
    if !bytecode && (args.method.is_some() || args.dot || args.list_methods || args.references) {
        anyhow::bail!("--method and --dot require a .class or .javap input");
    }
    if bytecode && (args.check || args.diff) {
        anyhow::bail!("--check and --diff are for Java source");
    }
    if bytecode && args.line_ending != LineEnding::Preserve {
        anyhow::bail!("--line-ending is for Java source");
    }
    let input = match (path, &args.file) {
        (Some(p), _) if class || jar => {
            bytecode::disassemble(p, args.javap.as_deref(), args.class_name.as_deref())?
        }
        (Some(p), _) => input::read(p)?,
        (_, Some(_)) => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            buf
        }
        _ if bytecode => anyhow::bail!("pass a file or - for standard input"),
        _ => include_str!("../examples/Parcel.java").to_owned(),
    };
    let text = if bytecode {
        let report = if args.dot {
            bytecode::graph(&input, args.method.as_deref())?
        } else {
            bytecode::format(&input, args.method.as_deref())?
        };
        if !args.quiet {
            log(
                "polose",
                format_args!("methods {}  ·  blocks {}", report.methods, report.blocks),
            );
        }
        if args.references {
            let mut found = Vec::new();
            for method in &report.details {
                for instruction in method["instructions"].as_array().unwrap() {
                    if !instruction["reference"].is_null() {
                        found.push(serde_json::json!({"method":method["signature"],"offset":instruction["offset"],"line":instruction["line"],"kind":instruction["reference"]["kind"],"symbol":instruction["reference"]["symbol"]}));
                    }
                }
            }
            if args.json {
                serde_json::to_string_pretty(&found)? + "\n"
            } else {
                found
                    .iter()
                    .map(|r| {
                        format!(
                            "{} @ {}  {}  {}\n",
                            r["method"].as_str().unwrap(),
                            r["offset"],
                            r["kind"].as_str().unwrap(),
                            r["symbol"].as_str().unwrap()
                        )
                    })
                    .collect()
            }
        } else if args.json {
            serde_json::to_string_pretty(
                &serde_json::json!({"kind":"bytecode","methods":report.details}),
            )? + "\n"
        } else if args.list_methods {
            report.names.join("\n") + "\n"
        } else {
            report.text
        }
    } else {
        let mut listing = source::format(&input, width);
        if args.line_ending != LineEnding::Preserve {
            listing.text = listing.text.replace("\r\n", "\n");
            if args.line_ending == LineEnding::Crlf {
                listing.text = listing.text.replace('\n', "\r\n");
            }
        }
        if !args.quiet {
            log(
                "polose",
                format_args!(
                    "{} lines  ·  {} blocks  ·  depth {}",
                    listing.text.lines().count(),
                    listing.blocks,
                    listing.depth
                ),
            );
        }
        if listing.unmatched > 0 {
            log(
                "notice",
                format_args!("{} unmatched braces preserved", listing.unmatched),
            );
        }
        if args.labels {
            let found = labels::collect(&listing.text);
            if args.json {
                serde_json::to_string_pretty(&found)? + "\n"
            } else {
                found
                    .iter()
                    .map(|(line, name)| format!("{line:>6}  {name}\n"))
                    .collect()
            }
        } else if args.json {
            serde_json::to_string_pretty(
                &serde_json::json!({"kind":"java","lines":listing.text.lines().count(),"blocks":listing.blocks,"max_depth":listing.depth,"unmatched_braces":listing.unmatched,"changed":input!=listing.text,"formatted":listing.text}),
            )? + "\n"
        } else {
            listing.text
        }
    };
    if args.diff {
        let name = path
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or("stdin".into());
        let diff = similar::TextDiff::configure()
            .timeout(std::time::Duration::from_secs(2))
            .diff_lines(&input, &text);
        write!(
            io::stdout().lock(),
            "{}",
            diff.unified_diff().header(&name, "formatted")
        )?;
        return Ok(input == text);
    } else if args.check {
        if input != text {
            if !args.quiet {
                let before: Vec<_> = input.split_inclusive('\n').collect();
                let after: Vec<_> = text.split_inclusive('\n').collect();
                let changed = (0..before.len().max(after.len()))
                    .find(|&i| before.get(i) != after.get(i))
                    .unwrap_or(0);
                log(
                    "check",
                    format_args!("formatting differs at line {}", changed + 1),
                );
                for (label, line) in [
                    ("before", before.get(changed)),
                    ("after", after.get(changed)),
                ] {
                    let excerpt: String = line
                        .copied()
                        .unwrap_or("<end of file>")
                        .chars()
                        .take(100)
                        .flat_map(char::escape_debug)
                        .collect();
                    log(label, excerpt);
                }
            }
            return Ok(false);
        }
    } else if args.tree
        || (args.file.is_none() && args.out.is_none() && !args.stdout && !args.json && !args.labels)
    {
        if args
            .lines
            .is_some_and(|(start, _)| start > text.lines().count())
        {
            anyhow::bail!(
                "start line exceeds the {} formatted lines",
                text.lines().count()
            );
        }
        preview(&text, if bytecode { 2 } else { width }, args.lines)?;
    } else if args.stdout
        || args.references
        || args.labels
        || args.json
        || (args.list_methods && args.out.is_none())
        || (path.is_none() && args.out.is_none())
    {
        io::stdout().lock().write_all(text.as_bytes())?;
    } else {
        let dest = args
            .out
            .or_else(|| {
                path.map(|p| {
                    let dest = output_path(p, bytecode);
                    if args.dot {
                        dest.with_extension("dot")
                    } else {
                        dest
                    }
                })
            })
            .context("missing destination")?;
        output::save(&dest, &text)?;
        if !args.quiet {
            log("saved", dest.display());
        }
    }
    if !args.quiet {
        log(
            "done",
            format_args!("{:.2} ms", start.elapsed().as_secs_f64() * 1000.0),
        );
    }
    Ok(true)
}

fn collect_files(
    root: &Path,
    recursive: bool,
    exclusions: &[String],
    paths: &mut Vec<PathBuf>,
) -> Result<()> {
    for entry in fs::read_dir(root).with_context(|| format!("cannot read {}", root.display()))? {
        let entry = entry?;
        if exclusions
            .iter()
            .any(|name| entry.file_name() == std::ffi::OsStr::new(name))
        {
            continue;
        }
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_file()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("java"))
            && !entry.file_name().to_string_lossy().contains(".polose.")
        {
            paths.push(path);
        } else if recursive && kind.is_dir() {
            collect_files(&path, true, exclusions, paths)?;
        }
    }
    Ok(())
}

fn run_directory(root: &Path, args: &Args) -> Result<bool> {
    if args.out.is_some()
        || args.stdout
        || args.tree
        || args.method.is_some()
        || args.list_methods
        || args.bytecode
        || args.dot
        || args.list_classes
        || args.class_name.is_some()
        || args.json
        || args.class_info
        || args.jar_info
        || args.labels
        || args.references
    {
        anyhow::bail!("directory mode supports Java files with --indent or --check or --quiet");
    }
    let mut paths = Vec::new();
    collect_files(root, args.recursive, &args.exclusions, &mut paths)?;
    paths.sort();
    if paths.is_empty() {
        anyhow::bail!("no Java files found in {}", root.display());
    }
    let mut failed = 0;
    let mut unchanged = true;
    for path in &paths {
        let mut item = args.clone();
        item.file = Some(path.clone());
        item.recursive = false;
        item.exclusions.clear();
        if !args.quiet {
            log("file", path.display());
        }
        match run(item) {
            Ok(same) => unchanged &= same,
            Err(error) => {
                log("error", format_args!("{}  {error:#}", path.display()));
                failed += 1;
            }
        }
    }
    if !args.quiet {
        log(
            "batch",
            format_args!("files {}  failed {failed}", paths.len()),
        );
    }
    if failed > 0 {
        anyhow::bail!("{failed} files could not be processed");
    }
    Ok(unchanged)
}

fn entry() -> Result<bool> {
    let matches = Args::command().get_matches();
    let mut args = Args::from_arg_matches(&matches).map_err(anyhow::Error::new)?;
    if let Some(path) = args.config.as_deref() {
        let settings = config::load(path)?;
        let explicit =
            |name| matches.value_source(name) == Some(clap::parser::ValueSource::CommandLine);
        if !explicit("indent") {
            if let Some(value) = settings.indent {
                args.indent = value;
            }
        }
        if !explicit("line_ending") {
            if let Some(value) = settings.line_ending {
                args.line_ending =
                    LineEnding::from_str(&value, false).map_err(anyhow::Error::msg)?;
            }
        }
        if !explicit("color") {
            if let Some(value) = settings.color {
                args.color = Color::from_str(&value, false).map_err(anyhow::Error::msg)?;
            }
        }
        if !explicit("exclusions") && args.file.as_deref().is_some_and(Path::is_dir) {
            args.exclusions = settings.exclude;
        }
    }
    let _ = COLOR.set(args.color);
    run(args)
}

fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    match entry() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e)
            if e.downcast_ref::<io::Error>()
                .is_some_and(|err| err.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(e) => {
            log("error", format_args!("{e:#}"));
            ExitCode::from(2)
        }
    }
}
