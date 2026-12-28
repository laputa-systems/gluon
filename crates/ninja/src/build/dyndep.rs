//! Minimal dyndep file parser.
//!
//! Dyndep files are emitted by build steps to declare additional
//! implicit inputs/outputs (and an optional `restat = 1`) for a target
//! build statement *after* the manifest has been parsed. The format is
//! a tiny subset of build.ninja:
//!
//! ```text
//! ninja_dyndep_version = 1
//! build OUT [| IMP_OUT...]: dyndep [| IMP_IN...]
//!   restat = 1
//! ```
//!
//! Only `dyndep` may appear as the rule name. Paths are written as in
//! build.ninja, with the same escapes.

use crate::graph::{Edge, State};
use crate::manifest::{Parser, canonical, expand_simple};
use std::borrow::Cow;
use std::collections::HashMap;

#[derive(Debug, Default)]
pub(crate) struct DyndepFile {
    /// Map of explicit-output name → declarations for the matching edge.
    pub entries: HashMap<String, DyndepEntry>,
}

impl DyndepFile {
    pub(crate) fn entry_for(&self, outputs: &[String]) -> Option<&DyndepEntry> {
        outputs.iter().find_map(|output| self.entries.get(output))
    }
}

#[derive(Debug, Default)]
pub(crate) struct DyndepEntry {
    pub implicit_outputs: Vec<String>,
    pub implicit_inputs: Vec<String>,
    pub restat: bool,
}

/// The dyndep files that the manifest names and what loading them changed.
#[derive(Debug, Default)]
pub(crate) struct Dyndeps {
    /// The files not loaded yet, each with the edges bound to it, in the order
    /// the manifest names them.
    unloaded: Vec<(String, Vec<usize>)>,
    /// How many implicit inputs an edge had in the manifest.
    declared_inputs: HashMap<usize, usize>,
}

impl Dyndeps {
    pub(crate) fn new(state: &State) -> Self {
        let mut unloaded: Vec<(String, Vec<usize>)> = Vec::new();
        let mut known = HashMap::new();
        for (index, edge) in state.edges.iter().enumerate() {
            let Some(path) = &edge.dyndep else { continue };
            let slot = *known.entry(path).or_insert(unloaded.len());
            if slot == unloaded.len() {
                unloaded.push((path.clone(), Vec::new()));
            }
            unloaded[slot].1.push(index);
        }
        Self { unloaded, declared_inputs: HashMap::new() }
    }

    /// The files still to load for the edges that `planned` accepts.
    pub(crate) fn pending(&self, planned: impl Fn(usize) -> bool) -> impl Iterator<Item = &str> {
        self.unloaded
            .iter()
            .filter(move |(_, edges)| edges.iter().any(|&index| planned(index)))
            .map(|(path, _)| path.as_str())
    }

    pub(crate) fn is_loaded(&self, path: &str) -> bool {
        self.unloaded.iter().all(|(unloaded, _)| unloaded != path)
    }

    /// The implicit inputs that the manifest gave an edge. Unlike those, an
    /// input that a dyndep file added may be missing.
    pub(crate) fn manifest_inputs<'a>(&self, index: usize, edge: &'a Edge) -> &'a [String] {
        let count = self.declared_inputs.get(&index).copied();
        &edge.implicit_inputs[..count.unwrap_or(edge.implicit_inputs.len())]
    }

    /// Add what the file at `path` says to every edge bound to it. Returns
    /// whether any of them gained an input or an output.
    pub(crate) fn load(&mut self, state: &mut Cow<'_, State>, path: &str) -> Result<bool, String> {
        let Some(position) = self.unloaded.iter().position(|(unloaded, _)| unloaded == path) else {
            return Ok(false);
        };
        let file = read(path)?;
        let (_, edges) = self.unloaded.remove(position);
        let state = state.to_mut();
        let mut changed = false;
        for index in edges {
            let edge = &mut state.edges[index];
            let Some(entry) = file.entry_for(&edge.outputs) else {
                return Err(format!("'{}' not mentioned in its dyndep file '{path}'", edge.outputs[0]));
            };
            self.declared_inputs.entry(index).or_insert(edge.implicit_inputs.len());
            changed |= !entry.implicit_inputs.is_empty() || !entry.implicit_outputs.is_empty();
            for output in &entry.implicit_outputs {
                if state.producers.insert(output.clone(), index).is_some() {
                    return Err(format!("multiple rules generate {output}"));
                }
                edge.implicit_outputs.push(output.clone());
            }
            edge.implicit_inputs.extend_from_slice(&entry.implicit_inputs);
            if entry.restat {
                edge.bindings.insert("restat".to_string(), "1".to_string());
            }
        }
        Ok(changed)
    }
}

pub(crate) fn read(path: &str) -> Result<DyndepFile, String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("loading dyndep '{path}': {e}"))?;
    parse(&source).map_err(|e| format!("dyndep '{path}': {e}"))
}

pub(crate) fn parse(src: &str) -> Result<DyndepFile, String> {
    let mut parser = Parser::new(src);
    let mut file = DyndepFile::default();
    let mut bindings = HashMap::new();
    loop {
        parser.skip_blank_and_comments();
        if parser.eof() {
            break;
        }
        let word = parser.word();
        if word == "build" {
            if bindings.is_empty() {
                return Err("expected 'ninja_dyndep_version = ...'".into());
            }
            let (output, entry) = parse_build(&mut parser, &bindings)?;
            if file.entries.contains_key(&output) {
                return Err(format!("multiple statements for '{output}'"));
            }
            file.entries.insert(output, entry);
            continue;
        }
        if !bindings.is_empty() {
            return Err(format!("unexpected dyndep statement: {word}"));
        }
        if word != "ninja_dyndep_version" || !parser.accept('=') {
            return Err("expected 'ninja_dyndep_version = ...'".into());
        }
        let version = expand_simple(&parser.read_value(), &bindings, None, None);
        if !matches!(version.as_str(), "1" | "1.0") {
            return Err(format!("unsupported 'ninja_dyndep_version = {version}'"));
        }
        bindings.insert(word, version);
    }
    if bindings.is_empty() {
        return Err("expected 'ninja_dyndep_version = ...'".into());
    }
    Ok(file)
}

/// Parse `OUT [| IMP_OUT...]: dyndep [| IMP_IN...]` and its bindings into the
/// explicit output, which names the edge, and what the file adds to that edge.
fn parse_build(parser: &mut Parser<'_>, bindings: &HashMap<String, String>) -> Result<(String, DyndepEntry), String> {
    let paths = |parser: &mut Parser<'_>| -> Result<Vec<String>, String> {
        let mut paths = Vec::new();
        while let Some(path) = parser.next_path()? {
            paths.push(canonical(expand_simple(&path, bindings, None, None)));
        }
        Ok(paths)
    };
    let mut outputs = paths(parser)?;
    if outputs.len() > 1 {
        return Err("explicit outputs not supported".into());
    }
    let output = outputs.pop().ok_or("expected output before ':'")?;
    let implicit_outputs = if parser.accept('|') { paths(parser)? } else { Vec::new() };
    if !parser.accept(':') {
        return Err(format!("expected ':' in dyndep build line for '{output}'"));
    }
    let rule = parser.word();
    if rule != "dyndep" {
        return Err(format!("dyndep build line must use 'dyndep' rule, got '{rule}'"));
    }
    if !paths(parser)?.is_empty() {
        return Err("explicit inputs not supported".into());
    }
    let implicit_inputs = if parser.accept('|') { paths(parser)? } else { Vec::new() };
    if parser.accept('|') {
        return Err("order-only inputs not supported".into());
    }
    parser.expect_newline()?;
    let mut restat = false;
    while parser.peek_indent() {
        let key = parser.word();
        if key.is_empty() {
            parser.skip_line();
            continue;
        }
        if key != "restat" || !parser.accept('=') {
            return Err("binding is not 'restat'".into());
        }
        restat = !expand_simple(&parser.read_value(), bindings, None, None).is_empty();
    }
    Ok((output, DyndepEntry { implicit_outputs, implicit_inputs, restat }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_keep_escaped_characters() {
        let file = parse(
            "ninja_dyndep_version = 1\nbuild out$ dir/a$:b | c$$d.mod $\n  é.mod: dyndep | in$ dir/x.mod y.mod\n  restat = 1\n",
        )
        .unwrap();
        let entry = &file.entries["out dir/a:b"];
        assert_eq!(entry.implicit_outputs, ["c$d.mod", "é.mod"]);
        assert_eq!(entry.implicit_inputs, ["in dir/x.mod", "y.mod"]);
        assert!(entry.restat);
    }

    #[test]
    fn what_ninja_rejects_is_an_error() {
        for (body, expected) in [
            ("", "expected 'ninja_dyndep_version = ...'"),
            ("build a: dyndep\n", "expected 'ninja_dyndep_version = ...'"),
            ("ninja_dyndep_version = 2\n", "unsupported 'ninja_dyndep_version = 2'"),
            ("ninja_dyndep_version = 1\nbuild a b: dyndep\n", "explicit outputs not supported"),
            ("ninja_dyndep_version = 1\nbuild a: dyndep b\n", "explicit inputs not supported"),
            ("ninja_dyndep_version = 1\nbuild a: dyndep || b\n", "order-only inputs not supported"),
            ("ninja_dyndep_version = 1\nbuild a: dyndep\nbuild a: dyndep\n", "multiple statements for 'a'"),
            ("ninja_dyndep_version = 1\nbuild a: dyndep\n  depfile = b\n", "binding is not 'restat'"),
        ] {
            assert_eq!(parse(body).unwrap_err(), expected, "{body}");
        }
    }
}
