//! Machine files: the ini files that `--native-file` and `--cross-file` name.
use crate::objects::{MachineInfoData, Object};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// The sections of one or more machine files, where a later file wins.
#[derive(Debug, Clone, Default)]
pub struct MachineFile {
    sections: BTreeMap<String, BTreeMap<String, Object>>,
}

/// What the machine files say about the machine that builds and, in a cross
/// build, about the one that runs the result.
#[derive(Debug, Clone, Default)]
pub struct Machines {
    pub build: MachineFile,
    pub cross: Option<MachineFile>,
}

impl Machines {
    pub fn host(&self) -> &MachineFile {
        self.cross.as_ref().unwrap_or(&self.build)
    }

    pub fn of(&self, native: bool) -> &MachineFile {
        if native { &self.build } else { self.host() }
    }

    /// The machine that runs the result.
    pub fn host_info(&self) -> Result<MachineInfoData, String> {
        let build = MachineInfoData::detect();
        let host = match self.cross.as_ref() {
            Some(file) => file.machine_info("host_machine")?.unwrap_or(build.clone()),
            None => build.clone(),
        };
        if host.system != build.system {
            return Err(format!("Cannot build for {} on {}: only another processor is supported.", host.system, build.system));
        }
        Ok(host)
    }

    pub fn target_info(&self) -> Result<MachineInfoData, String> {
        match self.cross.as_ref().map(|file| file.machine_info("target_machine")).transpose()?.flatten() {
            Some(target) => Ok(target),
            None => self.host_info(),
        }
    }

    /// Whether the host is another machine, which has no tools here by default.
    pub fn host_is_foreign(&self) -> bool {
        self.host_info().is_ok_and(|host| host != MachineInfoData::detect())
    }

    /// Whether targets for the two machines need two sets of compilers.
    pub fn has_two_toolchains(&self) -> bool {
        self.host_is_foreign() || self.cross.as_ref().is_some_and(|file| file.sections.contains_key("binaries"))
    }

    /// The command that runs host programs, if this machine can't run them
    /// itself. It is empty when the machine file gives none.
    pub fn exe_wrapper(&self) -> Option<Vec<String>> {
        let needed = match self.host().get("properties", "needs_exe_wrapper") {
            Some(needed) => matches!(needed, Object::Bool(true)),
            None => {
                let runs = |family: &str| {
                    let own = MachineInfoData::detect().cpu_family;
                    family == own || (family == "x86" && own == "x86_64")
                };
                self.host_info().is_ok_and(|host| !runs(&host.cpu_family))
            }
        };
        needed.then(|| self.host().program("exe_wrapper").unwrap_or_default())
    }

    /// The command for a tool that works on host files, or on files of the build
    /// machine if `native`: from the machine file, the environment, or the
    /// search path.
    pub fn tool(&self, native: bool, name: &str, variable: &str) -> Option<Vec<String>> {
        let from_environment = || {
            let value = match self.cross {
                Some(_) if native => std::env::var(format!("{variable}_FOR_BUILD")),
                _ => std::env::var(variable),
            }
            .ok()?;
            let words = if Path::new(&value).exists() { vec![value] } else { crate::cli::split_command(&value) };
            (!words.is_empty()).then_some(words)
        };
        let default = || (native || !self.host_is_foreign()).then(|| vec![name.to_string()]);
        self.of(native).program(name).or_else(from_environment).or_else(default)
    }
}

impl MachineFile {
    pub fn read(paths: &[String], source_dir: &str) -> Result<Self, String> {
        let mut raw: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for path in paths {
            let content = std::fs::read_to_string(path).map_err(|e| format!("Cannot read machine file {path}: {e}"))?;
            let directory = Path::new(path).parent().map_or(String::new(), |parent| parent.to_string_lossy().into_owned());
            let content = content.replace("@GLOBAL_SOURCE_ROOT@", source_dir).replace("@DIRNAME@", &directory);
            let sections = read_sections(&content).map_err(|e| format!("Malformed machine file: {path}: {e}"))?;
            for (name, entries) in sections {
                match raw.iter_mut().find(|(known, _)| *known == name) {
                    None => raw.push((name, entries)),
                    Some((_, known)) => {
                        for (key, value) in entries {
                            match known.iter_mut().find(|(known, _)| *known == key) {
                                Some(entry) => entry.1 = value,
                                None => known.push((key, value)),
                            }
                        }
                    }
                }
            }
        }

        let home = std::env::var("HOME").unwrap_or_else(|_| "~".to_string());
        let mut constants = HashMap::from([
            ("True".to_string(), Object::Bool(true)),
            ("False".to_string(), Object::Bool(false)),
            ("~".to_string(), Object::String(home)),
        ]);
        // Every section can use the constants, wherever they stand.
        if let Some((_, entries)) = raw.iter().find(|(name, _)| name == "constants") {
            constants = evaluate_section(entries, &constants)?.0;
        }
        let mut sections = BTreeMap::new();
        for (name, entries) in raw.iter().filter(|(name, _)| name != "constants") {
            sections.insert(name.clone(), evaluate_section(entries, &constants)?.1);
        }
        Ok(Self { sections })
    }

    /// The options that the file sets, as `name` or `subproject:name`. Where a
    /// key comes twice, the later one counts.
    pub fn options(&self) -> Result<Vec<(String, &Object)>, String> {
        let mut options = Vec::new();
        for (section, entries) in &self.sections {
            let is_language_option = |key: &str| {
                let languages = ["c", "cpp", "objc", "objcpp", "rust", "d", "fortran", "vala", "cython", "nasm"];
                key.strip_suffix("_args").is_some_and(|key| languages.contains(&key.strip_suffix("_link").unwrap_or(key)))
            };
            let (project, kind) = section.split_once(':').unwrap_or(("", section));
            if let Some((_, rest)) = kind.rsplit_once(':') {
                let project = kind.split(':').rev().nth(1).unwrap_or_default();
                return Err(format!("Subproject options should always be set as `[subproject:section]`. Replace `[{section}]` with `[{project}:{rest}]`"));
            }
            for (key, value) in entries {
                // The first two are the places of older Meson versions.
                let rank = match kind {
                    "paths" => 0,
                    "properties" if is_language_option(key) => 1,
                    "built-in options" | "project options" => 2,
                    _ => continue,
                };
                if key.contains(':') {
                    return Err(format!("Do not set subproject options in the [{section}] section, use [subproject:built-in options] or [subproject:project options] instead: '{key}'"));
                }
                let key = if project.is_empty() { key.clone() } else { format!("{project}:{key}") };
                options.push((rank, key, value));
            }
        }
        options.sort_by_key(|(rank, ..)| *rank);
        Ok(options.into_iter().map(|(_, key, value)| (key, value)).collect())
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&Object> {
        self.sections.get(section)?.get(key)
    }

    fn machine_info(&self, section: &str) -> Result<Option<MachineInfoData>, String> {
        let Some(entries) = self.sections.get(section) else {
            return Ok(None);
        };
        let text = |key: &str| entries.get(key).map(Object::to_string_value);
        let needed = |key: &str| text(key).ok_or_else(|| format!("[{section}] in the machine file has no {key}"));
        let system = needed("system")?;
        Ok(Some(MachineInfoData {
            cpu_family: needed("cpu_family")?,
            cpu: needed("cpu")?,
            endian: needed("endian")?,
            kernel: text("kernel").unwrap_or_default(),
            subsystem: text("subsystem").unwrap_or_default(),
            system,
        }))
    }

    /// The command that `[binaries]` gives for a program.
    pub fn program(&self, name: &str) -> Option<Vec<String>> {
        let entry = self.get("binaries", name).or_else(|| match name {
            "pkg-config" => self.get("binaries", "pkgconfig"),
            _ => None,
        })?;
        let words = match entry {
            Object::Array(words) => words.iter().map(Object::to_string_value).collect(),
            word => vec![word.to_string_value()],
        };
        words.first().is_some_and(|word: &String| !word.trim().is_empty()).then_some(words)
    }
}

/// The full paths of machine files: from the current directory, from the
/// source, or from where a system keeps them.
pub fn find_files(names: &[String], kind: &str, source_dir: &str) -> Result<Vec<String>, String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let variable = |name: &str, default: &str| std::env::var(name).ok().filter(|value| !value.is_empty()).unwrap_or(default.to_string());
    let shared = [variable("XDG_DATA_HOME", &format!("{home}/.local/share")), variable("XDG_DATA_DIRS", "/usr/local/share:/usr/share")].join(":");
    let mut found = Vec::new();
    for name in names {
        let shared = shared.split(':').map(|dir| Path::new(dir).join("meson").join(kind).join(name));
        let file = [Path::new(name).to_path_buf(), Path::new(source_dir).join(name)].into_iter().chain(shared).find(|path| path.is_file());
        let path = file.ok_or_else(|| format!("Cannot find specified {kind} file: {name}"))?;
        let path = std::path::absolute(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        found.push(path.to_string_lossy().into_owned());
    }
    Ok(found)
}

/// The entries of a file as Python's configparser reads them: a line that is
/// indented more than its key goes on with the value above it.
fn read_sections(content: &str) -> Result<Vec<(String, Vec<(String, String)>)>, String> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut key_indent = None;
    for (at, line) in content.lines().enumerate() {
        let text = line.trim();
        let indent = line.len() - line.trim_start().len();
        if text.starts_with(['#', ';']) {
            continue;
        }
        let entries = sections.last_mut().map(|(_, entries)| entries);
        if let (Some(outer), Some(entry)) = (key_indent, entries.and_then(|entries| entries.last_mut()))
            && (text.is_empty() || indent > outer)
        {
            entry.1.push('\n');
            entry.1.push_str(text);
            continue;
        }
        if text.is_empty() {
            continue;
        }
        if let Some(name) = text.strip_prefix('[').and_then(|rest| rest.split_once(']')).map(|(name, _)| name) {
            if sections.iter().any(|(known, _)| known == name) {
                return Err(format!("line {}: section '{name}' already exists", at + 1));
            }
            sections.push((name.to_string(), Vec::new()));
            key_indent = None;
            continue;
        }
        let Some((name, entries)) = sections.last_mut() else {
            return Err(format!("line {}: no section header before '{text}'", at + 1));
        };
        let Some((key, value)) = text.split_once('=') else {
            return Err(format!("line {}: '{text}' is not an entry", at + 1));
        };
        let key = key.trim();
        if entries.iter().any(|(known, _)| known == key) {
            return Err(format!("line {}: '{key}' in section '{name}' already exists", at + 1));
        }
        entries.push((key.to_string(), value.trim().to_string()));
        key_indent = Some(indent);
    }
    Ok(sections)
}

/// The names that the values can use afterwards, and the entries themselves.
type Evaluated = (HashMap<String, Object>, BTreeMap<String, Object>);

fn evaluate_section(entries: &[(String, String)], constants: &HashMap<String, Object>) -> Result<Evaluated, String> {
    let mut scope = constants.clone();
    let mut values = BTreeMap::new();
    for (key, text) in entries {
        if key.contains([' ', '\t', '\'', '"']) {
            return Err(format!("Malformed variable name '{key}' in machine file."));
        }
        let value = Reader { text, scope: &scope, depth: 0 }
            .value()
            .map_err(|e| format!("Malformed value in machine file variable '{key}': {e}."))?;
        scope.insert(key.clone(), value.clone());
        values.insert(key.clone(), value);
    }
    Ok((scope, values))
}

/// Reads one value: strings, numbers, booleans, arrays and names, with `+` and `/`.
struct Reader<'a> {
    text: &'a str,
    scope: &'a HashMap<String, Object>,
    /// Open brackets, in which a value can go on in the next line.
    depth: usize,
}

impl Reader<'_> {
    fn value(mut self) -> Result<Object, String> {
        let value = self.sum()?;
        self.skip_blanks();
        match self.text.chars().next() {
            None | Some('\n') => Ok(value),
            Some(_) => Err(self.unexpected()),
        }
    }

    fn unexpected(&self) -> String {
        match self.text.lines().next() {
            Some(rest) if !rest.is_empty() => format!("unexpected '{rest}'"),
            _ => "value cannot be empty".to_string(),
        }
    }

    fn skip_blanks(&mut self) {
        let inside = self.depth > 0;
        loop {
            self.text = self.text.trim_start_matches(|c| c == ' ' || c == '\t' || c == '\r' || (inside && c == '\n'));
            if !self.text.starts_with('#') {
                return;
            }
            self.text = &self.text[self.text.find('\n').unwrap_or(self.text.len())..];
        }
    }

    fn take(&mut self, token: char) -> bool {
        self.skip_blanks();
        let rest = self.text.strip_prefix(token);
        self.text = rest.unwrap_or(self.text);
        rest.is_some()
    }

    fn sum(&mut self) -> Result<Object, String> {
        let mut left = self.path()?;
        while self.take('+') {
            left = match (left, self.path()?) {
                (Object::String(left), Object::String(right)) => Object::String(left + &right),
                (Object::Array(mut left), Object::Array(right)) => {
                    left.extend(right);
                    Object::Array(left)
                }
                _ => return Err("only two strings or two arrays can be added".to_string()),
            };
        }
        Ok(left)
    }

    fn path(&mut self) -> Result<Object, String> {
        let mut left = self.atom()?;
        while self.take('/') {
            left = match (left, self.atom()?) {
                (Object::String(left), Object::String(right)) => {
                    let joined = if right.starts_with('/') || left.is_empty() {
                        right
                    } else {
                        format!("{}/{right}", left.strip_suffix('/').unwrap_or(&left))
                    };
                    Object::String(joined)
                }
                _ => return Err("only two strings can be joined with /".to_string()),
            };
        }
        Ok(left)
    }

    fn items(&mut self) -> Result<Object, String> {
        let mut items = Vec::new();
        while !self.take(']') {
            let item = self.sum()?;
            if !matches!(item, Object::String(_)) {
                return Err("an array holds strings only".to_string());
            }
            items.push(item);
            if !self.take(',') {
                if self.take(']') {
                    break;
                }
                return Err(self.unexpected());
            }
        }
        Ok(Object::Array(items))
    }

    fn atom(&mut self) -> Result<Object, String> {
        self.skip_blanks();
        for quote in ["'''", "'"] {
            if let Some(rest) = self.text.strip_prefix(quote) {
                // A backslash stands for itself, for the sake of Windows paths.
                let (string, rest) = rest.split_once(quote).ok_or("a string has no end")?;
                if quote == "'" && string.contains('\n') {
                    return Err("a string has no end".to_string());
                }
                self.text = rest;
                return Ok(Object::String(string.to_string()));
            }
        }
        if self.take('[') {
            self.depth += 1;
            let items = self.items();
            self.depth -= 1;
            return items;
        }
        if self.take('(') {
            self.depth += 1;
            let value = self.sum()?;
            let closed = self.take(')');
            self.depth -= 1;
            return if closed { Ok(value) } else { Err(self.unexpected()) };
        }
        let length = match self.text.chars().next() {
            Some('~') => 1,
            _ => self.text.find(|c: char| c != '_' && !c.is_ascii_alphanumeric()).unwrap_or(self.text.len()),
        };
        let (word, rest) = self.text.split_at(length);
        let value = match word {
            "" => return Err(self.unexpected()),
            "true" => Object::Bool(true),
            "false" => Object::Bool(false),
            number if number.starts_with(|c: char| c.is_ascii_digit()) => {
                let parsed = match number.get(..2).map(str::to_lowercase).as_deref() {
                    Some("0x") => i64::from_str_radix(&number[2..], 16),
                    Some("0o") => i64::from_str_radix(&number[2..], 8),
                    Some("0b") => i64::from_str_radix(&number[2..], 2),
                    Some(zero) if zero.starts_with('0') => return Err(self.unexpected()),
                    _ => number.parse(),
                };
                Object::Int(parsed.map_err(|_| self.unexpected())?)
            }
            name => self.scope.get(name).cloned().ok_or_else(|| format!("undefined constant '{name}'"))?,
        };
        self.text = rest;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> Result<String, String> {
        let scope = HashMap::from([("root".to_string(), Object::String("/opt/x".to_string()))]);
        Reader { text, scope: &scope, depth: 0 }.value().map(|value| value.to_display_string())
    }

    #[test]
    fn values_are_expressions() {
        for (text, expected) in [
            ("'007'", "007"),
            ("7", "7"),
            ("0x10", "16"),
            ("true # why", "true"),
            ("root / 'bin' / 'cc'", "/opt/x/bin/cc"),
            ("root / '/usr'", "/usr"),
            ("root + '-' + ('a' / 'b')", "/opt/x-a/b"),
            (r"'C:\new'", r"C:\new"),
            ("['a, b',\n# c\n'd',\n]", "['a, b', 'd']"),
            ("['a'] + [root / 'b']", "['a', '/opt/x/b']"),
            ("[]", "[]"),
            ("(\n'a'\n)", "a"),
            ("'''it's'''", "it's"),
        ] {
            assert_eq!(value(text).as_deref(), Ok(expected), "{text}");
        }
        for text in ["", "'a", "gcc", "['a' 'b']", "'a' 'b'", "[1]", "'a' + 1", "\"a\"", "('a'", "9x", "007", "-1"] {
            assert!(value(text).is_err(), "{text}: {:?}", value(text));
        }
    }

    #[test]
    fn sections_follow_configparser() {
        let sections = read_sections("# c\n[a]\nx = ['1',\n  '2']\n; c\ny= 'a=b'\n\n[b]\n z = 1\n").unwrap();
        assert_eq!(sections[0].1, [("x".to_string(), "['1',\n'2']".to_string()), ("y".to_string(), "'a=b'\n".to_string())]);
        assert_eq!(sections[1].1, [("z".to_string(), "1".to_string())]);
        for text in ["x = 1\n", "[a]\nx\n", "[a]\n[a]\n", "[a]\nx = 1\nx = 2\n"] {
            assert!(read_sections(text).is_err(), "{text}");
        }
    }
}
