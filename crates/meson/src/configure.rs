//! What `configure_file()` writes: a template with its names replaced, or a
//! header made from the values alone.
use crate::objects::Object;
use std::collections::BTreeMap;
use std::path::Path;

/// One value of the configuration data and its description.
pub type Values = BTreeMap<String, (Object, Option<String>)>;

/// The values of a `configuration:` argument.
pub fn values(configuration: &Object) -> Result<Values, String> {
    let values: Values = match configuration {
        Object::ConfigurationData(data) => data.values.borrow().clone().into_iter().collect(),
        Object::Dict(entries) => entries.iter().map(|(key, value)| (key.clone(), (value.clone(), None))).collect(),
        other => return Err(format!("configuration must be configuration data or a dictionary, not {}", other.type_name())),
    };
    for (key, (value, _)) in &values {
        if !matches!(value, Object::String(_) | Object::Int(_) | Object::Bool(_)) {
            return Err(format!("Configuration value '{key}' must be a string, a number or a boolean, not {}", value.type_name()));
        }
    }
    Ok(values)
}

/// How a template marks its names.
#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    /// `#mesondefine NAME` and `@NAME@`
    Meson,
    /// `#cmakedefine NAME`, `@NAME@` and `${NAME}`
    Cmake,
    /// `#cmakedefine NAME` and `@NAME@`
    CmakeAt,
}

impl Format {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "meson" => Ok(Self::Meson),
            "cmake" => Ok(Self::Cmake),
            "cmake@" => Ok(Self::CmakeAt),
            other => Err(format!("configure_file: format must be one of cmake, cmake@, meson, not {other}")),
        }
    }
}

/// Fills in templates and collects the names that have no value.
pub struct Template<'a> {
    pub format: Format,
    pub values: &'a Values,
    pub missing: Vec<String>,
}

impl<'a> Template<'a> {
    pub fn new(format: Format, values: &'a Values) -> Self {
        Self { format, values, missing: Vec::new() }
    }

    pub fn render(&mut self, content: &str) -> Result<String, String> {
        content.split_inclusive('\n').map(|line| self.line(line)).collect()
    }

    fn line(&mut self, line: &str) -> Result<String, String> {
        let is_cmake_define = |directive: &str| {
            directive.strip_prefix('#').is_some_and(|rest| rest.trim_start().starts_with("cmakedefine"))
        };
        let wrong = |format| Err(format!("Format error: saw \"{}\" when format set to \"{format}\"", line.trim()));
        if self.format == Format::Meson {
            if line.trim_start().starts_with("#mesondefine") {
                return self.meson_define(line);
            }
            if line.match_indices('#').any(|(at, _)| is_cmake_define(&line[at..])) {
                return wrong("meson");
            }
        } else {
            if is_cmake_define(line.trim_start()) {
                return self.cmake_define(line);
            }
            if line.contains("#mesondefine") {
                return wrong(if self.format == Format::Cmake { "cmake" } else { "cmake@" });
            }
        }
        self.replace_names(line)
    }

    /// Replace the names in text that is no define line.
    pub fn replace_names(&mut self, text: &str) -> Result<String, String> {
        match self.format {
            Format::Meson => Ok(self.replace_meson(text)),
            Format::Cmake | Format::CmakeAt => self.replace_cmake(text),
        }
    }

    fn meson_define(&mut self, line: &str) -> Result<String, String> {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let [_, name] = tokens[..] else {
            return Err(format!("#mesondefine does not contain exactly two tokens: {}", line.trim()));
        };
        Ok(match self.values.get(name).map(|(value, _)| value) {
            None => format!("/* #undef {name} */\n"),
            Some(Object::Bool(true)) => format!("#define {name}\n"),
            Some(Object::Bool(false)) => format!("#undef {name}\n"),
            Some(Object::String(value)) => {
                let define = format!("#define {name} {value}");
                // Meson warns of no missing name here.
                Template::new(self.format, self.values).replace_meson(&format!("{}\n", define.trim()))
            }
            Some(value) => format!("#define {name} {}\n", value.to_string_value()),
        })
    }

    fn cmake_define(&mut self, line: &str) -> Result<String, String> {
        let as_number = line.contains("cmakedefine01");
        let mut tokens = line.trim_start().trim_start_matches('#').split_whitespace().skip(1);
        let name = tokens.next().ok_or_else(|| format!("#cmakedefine has no name: {}", line.trim()))?;
        let value = self.values.get(name).map(|(value, _)| value);
        let is_set = match value {
            None => false,
            Some(Object::String(value)) => !value.is_empty(),
            Some(Object::Int(value)) => *value != 0,
            Some(value) => value.is_truthy(),
        };
        let define = if as_number {
            format!("#define {name} {}", i32::from(is_set))
        } else if is_set {
            let words: Vec<String> = tokens
                .map(|word| self.values.get(word).map_or_else(|| word.to_string(), |(value, _)| python_text(value)))
                .collect();
            format!("#define {name} {}", words.join(" "))
        } else {
            return Ok(format!("/* #undef {name} */\n"));
        };
        Template::new(self.format, self.values).replace_cmake(&format!("{}\n", define.trim()))
    }

    fn value_of(&mut self, name: &str, text: fn(&Object) -> String) -> String {
        match self.values.get(name) {
            Some((value, _)) => text(value),
            None => {
                if !self.missing.iter().any(|known| known == name) {
                    self.missing.push(name.to_string());
                }
                String::new()
            }
        }
    }

    /// Replace `@NAME@`. A backslash before the `@` keeps it: `\@NAME\@` gives
    /// `@NAME@`. Pairs of backslashes before an `@` give one each.
    fn replace_meson(&mut self, text: &str) -> String {
        let name_at = |start: usize| {
            let rest = text.get(start..)?;
            let name = rest.bytes().take_while(|c| c.is_ascii_alphanumeric() || b"-_".contains(c)).count();
            (name > 0).then(|| &rest[..name])
        };
        let mut result = String::with_capacity(text.len());
        let mut at = 0;
        while let Some(found) = text[at..].find(['@', '\\']) {
            result.push_str(&text[at..at + found]);
            at += found;
            let rest = &text[at..];
            let backslashes = rest.bytes().take_while(|c| *c == b'\\').count();
            if backslashes >= 2 && rest[backslashes..].starts_with('@') {
                result.push_str(&rest[..backslashes / 2]);
                at += backslashes / 2 * 2;
            } else if let Some(name) = name_at(at + 2).filter(|_| rest.starts_with("\\@"))
                && rest[2 + name.len()..].starts_with("\\@")
            {
                result.push_str(&format!("@{name}@"));
                at += name.len() + 4;
            } else if let Some(name) = name_at(at + 1).filter(|_| rest.starts_with('@') && !text[..at].ends_with('\\'))
                && rest[1 + name.len()..].starts_with('@')
            {
                result.push_str(&self.value_of(name, python_text));
                at += name.len() + 2;
            } else {
                result.push_str(&rest[..1]);
                at += 1;
            }
        }
        result.push_str(&text[at..]);
        result
    }

    /// Replace `@NAME@` and, unless the format leaves them alone, `${NAME}`,
    /// which may hold other names. As in Meson, the search goes on at the
    /// second character of a value.
    fn replace_cmake(&mut self, text: &str) -> Result<String, String> {
        const LIMIT: usize = 1 << 20;
        let mut line: Vec<char> = text.chars().collect();
        let starts = |line: &[char], at: usize| line[at..].starts_with(&['$', '{']);
        let mut at = 0;
        while at < line.len() {
            if line.len() > LIMIT {
                return Err(format!("The value of a name holds the name itself: {}", text.trim()));
            }
            if line[at] == '@' {
                if let Some(length) = line[at + 1..].iter().position(|c| *c == '@').filter(|length| *length > 0) {
                    let name: String = line[at + 1..at + 1 + length].iter().collect();
                    if name.chars().all(is_cmake_name) {
                        let value = self.value_of(&name, cmake_text);
                        line.splice(at..at + length + 2, value.chars());
                    }
                }
            } else if self.format == Format::Cmake && starts(&line, at) {
                let mut open = 1;
                let mut end = at + 2;
                while open > 0 {
                    if end >= line.len() {
                        let variable: String = line[at..].iter().collect();
                        return Err(format!("Found incomplete variable '{}'", variable.trim_end()));
                    }
                    if starts(&line, end) {
                        open += 1;
                        end += 1;
                    } else if line[end] == '}' {
                        open -= 1;
                    } else if !is_cmake_name(line[end]) && !matches!(line[end], '@' | '\n') {
                        return Err(invalid_character(&line[at + 2..end], line[end]));
                    }
                    end += 1;
                }
                let inner: String = line[at + 2..end - 1].iter().collect();
                let name = self.replace_cmake(&inner)?;
                if let Some(invalid) = name.chars().find(|c| !is_cmake_name(*c)) {
                    return Err(invalid_character(&line[at + 2..end - 1], invalid));
                }
                let value = self.value_of(&name, cmake_text);
                line.splice(at..end, value.chars());
            }
            at += 1;
        }
        Ok(line.into_iter().collect())
    }
}

fn is_cmake_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_/.+-".contains(c)
}

fn invalid_character(name: &[char], character: char) -> String {
    let name: String = name.iter().collect();
    format!("Found invalid character {character:?} in variable '{name}'")
}

/// As Python writes the value: a boolean has a capital.
fn python_text(value: &Object) -> String {
    match value {
        Object::Bool(true) => "True".to_string(),
        Object::Bool(false) => "False".to_string(),
        value => value.to_string_value(),
    }
}

fn cmake_text(value: &Object) -> String {
    match value {
        Object::Bool(value) => i32::from(*value).to_string(),
        value => value.to_string_value(),
    }
}

/// A file made from the values alone.
pub fn dump(values: &Values, output_format: &str, macro_name: Option<&str>) -> Result<String, String> {
    let (mut text, prefix) = match output_format {
        "json" => return Ok(dump_json(values)),
        "c" => {
            let guard = match macro_name.filter(|name| !name.is_empty()) {
                Some(name) => format!("#ifndef {name}\n#define {name}"),
                None => "#pragma once".to_string(),
            };
            let note = "/*\n * Autogenerated by the Meson build system.\n * Do not edit, your changes will be lost.\n */";
            (format!("{note}\n\n{guard}\n\n"), '#')
        }
        "nasm" => {
            let note = "; Autogenerated by the Meson build system.\n; Do not edit, your changes will be lost.";
            (format!("{note}\n\n"), '%')
        }
        other => return Err(format!("configure_file: output_format must be one of c, json, nasm, not {other}")),
    };
    for (name, (value, description)) in values {
        if let Some(description) = description.as_deref().filter(|text| !text.is_empty()) {
            text.push_str(&if prefix == '%' {
                format!("; {}\n", description.lines().collect::<Vec<_>>().join("\n; "))
            } else {
                format!("/* {description} */\n")
            });
        }
        text.push_str(&match value {
            Object::Bool(true) => format!("{prefix}define {name}\n\n"),
            Object::Bool(false) => format!("{prefix}undef {name}\n\n"),
            value => format!("{prefix}define {name} {}\n\n", value.to_string_value()),
        });
    }
    if prefix == '#' && macro_name.is_some_and(|name| !name.is_empty()) {
        text.push_str("#endif\n");
    }
    Ok(text)
}

/// The bytes that Python's `json.dump` writes with sorted keys.
fn dump_json(values: &Values) -> String {
    fn quoted(text: &str) -> String {
        let mut json = String::from('"');
        for c in text.chars() {
            match c {
                '"' => json.push_str("\\\""),
                '\\' => json.push_str("\\\\"),
                '\n' => json.push_str("\\n"),
                '\r' => json.push_str("\\r"),
                '\t' => json.push_str("\\t"),
                '\x08' => json.push_str("\\b"),
                '\x0c' => json.push_str("\\f"),
                ' '..='~' => json.push(c),
                _ => json.extend(c.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("\\u{unit:04x}"))),
            }
        }
        json + "\""
    }
    let entries: Vec<String> = values
        .iter()
        .map(|(name, (value, _))| match value {
            Object::String(value) => format!("{}: {}", quoted(name), quoted(value)),
            value => format!("{}: {}", quoted(name), value.to_string_value()),
        })
        .collect();
    format!("{{{}}}", entries.join(", "))
}

/// Write a generated file unless it holds the same already. It gets the mode of
/// its template, so that a script made from a program can run.
pub fn write(path: &str, contents: &[u8], template: Option<&str>) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|existing| existing == contents) {
        return Ok(());
    }
    replace(path, |new| {
        std::fs::write(new, contents)?;
        match template {
            Some(template) => std::fs::set_permissions(new, std::fs::metadata(template)?.permissions()),
            None => Ok(()),
        }
    })
}

/// Copy a file with its mode and its time.
pub fn copy(from: &str, to: &str) -> std::io::Result<()> {
    replace(to, |new| {
        std::fs::copy(from, new)?;
        std::fs::File::open(new)?.set_modified(std::fs::metadata(from)?.modified()?)
    })
}

/// Make a new file and put it in the place of the old one, which may have been
/// made read-only by an earlier setup.
fn replace(path: &str, make: impl FnOnce(&str) -> std::io::Result<()>) -> std::io::Result<()> {
    let new = format!("{path}~");
    match std::fs::remove_file(&new) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    make(&new).and_then(|()| std::fs::rename(&new, path))
}

/// Tell the user which names of a template have no value.
pub fn warn_missing(template: &Path, missing: &mut [String]) {
    if !missing.is_empty() {
        missing.sort();
        eprintln!(
            "WARNING: The variable(s) '{}' in the input file '{}' are not present in the given configuration data.",
            missing.join("', '"),
            template.display()
        );
    }
}
