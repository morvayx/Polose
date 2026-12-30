//! Read javap's instruction listings. No Java classes are loaded by Polose.
use anyhow::{bail, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::Path,
    process::Command,
};

pub fn disassemble(path: &Path, javap: Option<&Path>, class_name: Option<&str>) -> Result<String> {
    let file = path
        .canonicalize()
        .with_context(|| path.display().to_string())?;
    let executable = javap.unwrap_or(Path::new("javap"));
    let mut command = Command::new(executable);
    command.args([
        "-J-Duser.language=en",
        "-J-Dfile.encoding=UTF-8",
        "-p",
        "-c",
        "-l",
    ]);
    if let Some(name) = class_name {
        command.arg("-classpath").arg(file).arg(name);
    } else {
        command.arg(file);
    }
    let output = command.output().with_context(|| {
        format!(
            "could not start {} (install a JDK or pass a saved .javap listing)",
            executable.display()
        )
    })?;
    if !output.status.success() {
        bail!(
            "javap failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    String::from_utf8(output.stdout).context("expected UTF-8 output from javap")
}

#[derive(Default)]
struct Method<'a> {
    signature: &'a str,
    code: Vec<Instruction<'a>>,
    lines: BTreeMap<u32, u32>,
    handlers: Vec<Handler>,
}

struct Handler {
    start: u32,
    end: u32,
    target: u32,
    kind: String,
}

struct Instruction<'a> {
    pc: u32,
    op: &'a str,
    operand: &'a str,
    cases: Vec<(&'a str, u32)>,
}

impl Instruction<'_> {
    fn reference(&self) -> Option<serde_json::Value> {
        let (_, comment) = self.operand.split_once("//")?;
        let (kind, symbol) = comment.trim().split_once(' ')?;
        if !matches!(
            kind,
            "Method" | "InterfaceMethod" | "Field" | "class" | "InvokeDynamic" | "Dynamic"
        ) {
            return None;
        }
        Some(serde_json::json!({"kind":kind,"symbol":symbol.trim()}))
    }

    fn jump(&self) -> bool {
        self.op.starts_with("if") || matches!(self.op, "goto" | "goto_w" | "jsr" | "jsr_w")
    }

    fn terminal(&self) -> bool {
        self.op.ends_with("return") || matches!(self.op, "athrow" | "ret")
    }

    fn switch(&self) -> bool {
        matches!(self.op, "lookupswitch" | "tableswitch")
    }

    fn target(&self) -> Result<u32> {
        self.operand
            .split_whitespace()
            .next()
            .context("missing jump target")?
            .parse()
            .with_context(|| format!("invalid jump target at {}", self.pc))
    }
}

impl Method<'_> {
    fn summary(&self) -> Result<serde_json::Value> {
        let mut instructions = Vec::new();
        for instruction in &self.code {
            let mut targets: Vec<u32> = instruction.cases.iter().map(|&(_, pc)| pc).collect();
            if instruction.jump() {
                targets.push(instruction.target()?);
            }
            instructions.push(serde_json::json!({
                "offset":instruction.pc,"opcode":instruction.op,"operand":instruction.operand,
                "line":self.lines.range(..=instruction.pc).next_back().map(|(_,line)|line),
                "targets":targets,
                "reference":instruction.reference(),
                "cases":instruction.cases.iter().map(|&(key,pc)|serde_json::json!({"key":key,"target":pc})).collect::<Vec<_>>()
            }));
        }
        Ok(
            serde_json::json!({"name":self.name(),"signature":self.signature,"blocks":self.leaders()?,"instructions":instructions,"exception_ranges":self.handlers.iter().map(|h|serde_json::json!({"start":h.start,"end":h.end,"target":h.target,"type":h.kind})).collect::<Vec<_>>()}),
        )
    }

    fn validate(&self) -> Result<()> {
        let offsets: BTreeSet<u32> = self.code.iter().map(|i| i.pc).collect();
        if self.code.windows(2).any(|pair| pair[0].pc >= pair[1].pc) {
            bail!(
                "instruction offsets are not increasing in {}",
                self.signature
            );
        }
        for instruction in &self.code {
            let mut targets: Vec<u32> = instruction
                .cases
                .iter()
                .map(|&(_, target)| target)
                .collect();
            if instruction.jump() {
                targets.push(instruction.target()?);
            }
            for target in targets {
                if !offsets.contains(&target) {
                    bail!(
                        "missing instruction at branch target {target} in {}",
                        self.signature
                    );
                }
            }
            if instruction.switch() && !instruction.cases.iter().any(|&(key, _)| key == "default") {
                bail!("missing default target for switch at {}", instruction.pc);
            }
        }
        for Handler {
            start, end, target, ..
        } in &self.handlers
        {
            if start >= end || !offsets.contains(start) || !offsets.contains(target) {
                bail!("invalid exception handler in {}", self.signature);
            }
        }
        Ok(())
    }

    fn name(&self) -> &str {
        let prefix = self.signature.split('(').next().unwrap_or("");
        if prefix == "static {};" {
            return "<clinit>";
        }
        prefix.split_whitespace().last().unwrap_or("")
    }

    fn leaders(&self) -> Result<BTreeSet<u32>> {
        let mut starts = BTreeSet::new();
        let mut new_block = true;
        for ins in &self.code {
            if new_block {
                starts.insert(ins.pc);
            }
            if ins.jump() {
                starts.insert(ins.target()?);
            }
            starts.extend(ins.cases.iter().map(|&(_, pc)| pc));
            new_block = ins.jump() || ins.terminal() || ins.switch();
        }
        for handler in &self.handlers {
            starts.extend([handler.start, handler.end, handler.target]);
        }
        Ok(starts)
    }

    fn render(&self, out: &mut String) -> Result<usize> {
        let starts = self.leaders()?;
        writeln!(out, "{}", self.signature)?;
        let mut blocks = 0;
        for (i, ins) in self.code.iter().enumerate() {
            if starts.contains(&ins.pc) {
                blocks += 1;
                write!(out, "  B{:04}", ins.pc)?;
                if let Some((_, line)) = self.lines.range(..=ins.pc).next_back() {
                    write!(out, "  ·  line {line}")?;
                }
                writeln!(out)?;
            }
            write!(out, "    {:>4}  {}", ins.pc, ins.op)?;
            if ins.jump() {
                write!(out, " → B{:04}", ins.target()?)?;
            } else if !ins.switch() && !ins.operand.is_empty() {
                write!(out, "  {}", ins.operand)?;
            }
            writeln!(out)?;
            for (key, target) in &ins.cases {
                writeln!(out, "          {key:>8} → B{target:04}")?;
            }
            if let Some(next) = self.code.get(i + 1) {
                if starts.contains(&next.pc) {
                    if ins.op.starts_with("if") {
                        writeln!(out, "          otherwise → B{:04}", next.pc)?;
                    } else if !ins.terminal() && !ins.jump() && !ins.switch() {
                        writeln!(out, "          next → B{:04}", next.pc)?;
                    }
                }
            }
        }
        for Handler {
            start,
            end,
            target,
            kind,
        } in &self.handlers
        {
            writeln!(out, "  catch [{start}, {end}) → B{target:04}  {kind}")?;
        }
        Ok(blocks)
    }
}

#[derive(Default)]
pub struct Report {
    pub text: String,
    pub methods: usize,
    pub names: Vec<String>,
    pub details: Vec<serde_json::Value>,
    pub blocks: usize,
}

pub fn format(input: &str, filter: Option<&str>) -> Result<Report> {
    read(input, filter, false)
}
pub fn graph(input: &str, filter: Option<&str>) -> Result<Report> {
    read(input, filter, true)
}
fn read(input: &str, filter: Option<&str>, graph: bool) -> Result<Report> {
    let mut report = Report::default();
    if graph {
        report
            .text
            .push_str("digraph Polose {\n  node [shape=box fontname=\"monospace\"];\n");
    }
    let mut method = Method::default();
    let mut signature = "";
    let mut in_code = false;
    let mut in_switch = false;
    let mut exceptions = false;
    for raw in input.lines().map(Some).chain([None]) {
        if raw.is_none() && in_switch {
            bail!("unfinished switch table");
        }
        let line = raw.unwrap_or("}").trim();
        if line.is_empty() {
            continue;
        }
        if in_switch {
            if line == "}" {
                in_switch = false;
                continue;
            }
            let (key, pc) = line.split_once(':').context("unexpected switch entry")?;
            method
                .code
                .last_mut()
                .context("missing switch")?
                .cases
                .push((key, pc.trim().parse()?));
            continue;
        }
        if line.ends_with(';')
            && (line.contains('(') || line == "static {};")
            && !line.contains(':')
            || line == "}"
        {
            if !method.code.is_empty()
                && filter.is_none_or(|name| name == method.name() || name == method.signature)
            {
                method.validate()?;
                if report.methods != 0 {
                    report.text.push('\n');
                }
                report.blocks += if graph {
                    method.graph(&mut report.text, report.methods)?
                } else {
                    method.render(&mut report.text)?
                };
                report.names.push(method.signature.to_owned());
                report.details.push(method.summary()?);
                report.methods += 1;
            }
            method = Method::default();
            signature = line;
            in_code = false;
            exceptions = false;
            continue;
        }
        if line == "Code:" {
            method.signature = signature;
            in_code = true;
            continue;
        }
        if line.ends_with(':') && !line.starts_with(|c: char| c.is_ascii_digit()) {
            in_code = false;
            exceptions = line == "Exception table:";
            continue;
        }
        if let Some((number, pc)) = line.strip_prefix("line ").and_then(|s| s.split_once(':')) {
            method.lines.insert(pc.trim().parse()?, number.parse()?);
        } else if exceptions {
            let mut parts = line.split_whitespace();
            if let Some(start) = parts.next().and_then(|s| s.parse().ok()) {
                method.handlers.push(Handler {
                    start,
                    end: parts.next().context("missing handler end")?.parse()?,
                    target: parts.next().context("missing handler target")?.parse()?,
                    kind: parts.collect::<Vec<_>>().join(" "),
                });
            }
        } else if in_code {
            let Some((pc, tail)) = line.split_once(':') else {
                continue;
            };
            let Ok(pc) = pc.parse() else { continue };
            let tail = tail.trim();
            let (op, operand) = tail.split_once(char::is_whitespace).unwrap_or((tail, ""));
            let ins = Instruction {
                pc,
                op,
                operand: operand.trim(),
                cases: Vec::new(),
            };
            in_switch = ins.switch();
            method.code.push(ins);
        }
    }

    if report.methods == 0 {
        if let Some(name) = filter {
            bail!("no code found for method {name}")
        }
        bail!("no bytecode found in listing (use javap -p -c -l)")
    }
    if graph {
        report.text.push_str("}\n");
    }
    Ok(report)
}

fn dot_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}
impl Method<'_> {
    fn graph(&self, out: &mut String, method: usize) -> Result<usize> {
        let leaders = self.leaders()?;
        let mut blocks: Vec<&[Instruction<'_>]> = Vec::new();
        let mut from = 0;
        for i in 1..=self.code.len() {
            if i == self.code.len() || leaders.contains(&self.code[i].pc) {
                blocks.push(&self.code[from..i]);
                from = i;
            }
        }
        writeln!(out, "  subgraph cluster_{method} {{")?;
        writeln!(out, "    label=\"{}\";", dot_escape(self.signature))?;
        for (index, block) in blocks.iter().enumerate() {
            let start = block[0].pc;
            let mut label = format!("B{start:04}");
            for ins in *block {
                write!(label, "\n{}  {} {}", ins.pc, ins.op, ins.operand)?;
            }
            writeln!(
                out,
                "    m{method}_b{start} [label=\"{}\"];",
                dot_escape(&label)
            )?;
            let last = block.last().unwrap();
            let mut edges: Vec<(u32, String)> = Vec::new();
            if last.jump() {
                edges.push((
                    last.target()?,
                    if last.op.starts_with("if") {
                        "true".into()
                    } else {
                        String::new()
                    },
                ));
            }
            edges.extend(last.cases.iter().map(|&(key, pc)| (pc, key.to_string())));
            if (!last.terminal() && !last.jump() && !last.switch()) || last.op.starts_with("if") {
                if let Some(next) = blocks.get(index + 1) {
                    edges.push((
                        next[0].pc,
                        if last.op.starts_with("if") {
                            "false".into()
                        } else {
                            String::new()
                        },
                    ));
                }
            }
            for handler in &self.handlers {
                if block
                    .iter()
                    .any(|i| i.pc >= handler.start && i.pc < handler.end)
                {
                    edges.push((handler.target, format!("catch {}", handler.kind)));
                }
            }
            for (target, label) in edges {
                writeln!(
                    out,
                    "    m{method}_b{start} -> m{method}_b{target} [label=\"{}\"];",
                    dot_escape(&label)
                )?;
            }
        }
        writeln!(out, "  }}")?;
        Ok(blocks.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_catch_types_in_text_graph_and_json() {
        let input="void run();\nCode:\n0: nop\n1: return\n2: athrow\nException table:\nfrom to target type\n0 1 2 Class java/io/IOException";
        let report = format(input, None).unwrap();
        assert!(report.text.contains("Class java/io/IOException"));
        assert!(graph(input, None)
            .unwrap()
            .text
            .contains("catch Class java/io/IOException"));
        assert_eq!(
            report.details[0]["exception_ranges"][0]["type"],
            "Class java/io/IOException"
        );
    }

    #[test]
    fn rejects_broken_targets_and_duplicate_offsets() {
        for body in [
            "0: goto 12",
            "0: nop\n0: return",
            "0: lookupswitch {\n1: 8\n}\n8: return",
        ] {
            let input = format!("void run();\nCode:\n{body}");
            assert!(format(&input, None).is_err());
            assert!(graph(&input, None).is_err());
        }
    }

    #[test]
    fn accepts_end_of_code_as_an_exception_range_end() {
        let input = "void run();\nCode:\n0: nop\n1: return\n2: athrow\nException table:\nfrom to target type\n0 2 2 any";
        let report = format(input, None).unwrap();
        assert!(report.text.contains("catch [0, 2) → B0002"));
    }

    #[test]
    fn lists_signatures_and_selects_one_overload() {
        let input =
            "void run(int);\nCode:\n0: return\nvoid run(java.lang.String);\nCode:\n0: return";
        assert_eq!(format(input, None).unwrap().names.len(), 2);
        let report = format(input, Some("void run(int);")).unwrap();
        assert_eq!(report.names, vec!["void run(int);"]);
    }

    #[test]
    fn graph_separates_methods_and_escapes_labels() {
        let input = "void a();\nCode:\n0: ifeq 4\n3: return\n4: return\nvoid b();\nCode:\n0: ldc #1 // String \"quoted\"\n2: return";
        let report = graph(input, None).unwrap();
        assert_eq!(report.methods, 2);
        assert!(report.text.contains("m0_b0 -> m0_b4 [label=\"true\"]"));
        assert!(report.text.contains("m0_b0 -> m0_b3 [label=\"false\"]"));
        assert!(report.text.contains("m1_b0"));
        assert!(report.text.contains("\\\"quoted\\\""));
    }

    #[test]
    fn preserves_backward_edges_and_line_numbers() {
        let report=format("void run();\nCode:\n0: nop\n1: ifeq 7\n4: goto 0\n7: return\nLineNumberTable:\nline 14: 0",None).unwrap();
        assert_eq!(report.blocks, 3);
        assert!(report.text.contains("otherwise → B0004"));
        assert!(report.text.contains("goto → B0000"));
        assert!(report.text.contains("B0007  ·  line 14"));
    }

    #[test]
    fn colon_in_string_does_not_end_a_method() {
        let input = "void log();\nCode:\n0: ldc #1 // String key:\n2: return";
        assert!(format(input, None).unwrap().text.contains("return"));
    }

    #[test]
    fn rejects_an_incomplete_switch() {
        assert!(format("void m();\nCode:\n0: tableswitch {\n1: 12", None).is_err());
    }

    #[test]
    fn distinguishes_switch_keys_from_instruction_offsets() {
        let s="void a();\nCode:\n0: return\nvoid b();\nCode:\n0: lookupswitch { // 1\n-7: 20\ndefault: 21\n}\n20: return\n21: return";
        let report = format(s, Some("b")).unwrap();
        assert_eq!(report.methods, 1);
        assert_eq!(report.blocks, 3);
        assert!(report.text.contains("-7 → B0020"));
        assert!(!report.text.contains("void a"));
    }
}
