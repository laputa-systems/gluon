//! In-process reader for the pkg-config metadata used by dependency().
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct Package {
    version: String,
    variables: HashMap<String, String>,
    fields: HashMap<String, String>,
}

#[derive(Debug)]
pub(crate) struct Metadata {
    pub version: String,
    pub variables: HashMap<String, String>,
    pub cflags: Vec<String>,
    pub libs: Vec<String>,
}

struct Reader {
    paths: Vec<PathBuf>,
    sysroot: String,
    disable_uninstalled: bool,
    allow_system_cflags: bool,
    allow_system_libs: bool,
    packages: HashMap<String, Package>,
}

// pkgconf compares alternating numeric and alphabetic segments, ignoring
// punctuation. Numeric segments compare by magnitude, not integer width.
fn version_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        while a.first().is_some_and(|c| !c.is_ascii_alphanumeric() && *c != b'~') { a = &a[1..]; }
        while b.first().is_some_and(|c| !c.is_ascii_alphanumeric() && *c != b'~') { b = &b[1..]; }
        if a.first() == Some(&b'~') || b.first() == Some(&b'~') {
            match (a.first() == Some(&b'~'), b.first() == Some(&b'~')) {
                (true, true) => { a = &a[1..]; b = &b[1..]; continue; }
                (true, false) => return Ordering::Less,
                _ => return Ordering::Greater,
            }
        }
        if a.is_empty() || b.is_empty() { return a.len().cmp(&b.len()); }
        let numeric = a[0].is_ascii_digit();
        if numeric != b[0].is_ascii_digit() { return if numeric { Ordering::Greater } else { Ordering::Less }; }
        let segment = |s: &[u8]| s.iter().position(|c| if numeric { !c.is_ascii_digit() } else { !c.is_ascii_alphabetic() }).unwrap_or(s.len());
        let (na, nb) = (segment(a), segment(b));
        let (mut sa, mut sb) = (&a[..na], &b[..nb]);
        if numeric {
            while sa.first() == Some(&b'0') { sa = &sa[1..]; }
            while sb.first() == Some(&b'0') { sb = &sb[1..]; }
            let cmp = sa.len().cmp(&sb.len());
            if cmp != Ordering::Equal { return cmp; }
        }
        let cmp = sa.cmp(sb);
        if cmp != Ordering::Equal { return cmp; }
        a = &a[na..]; b = &b[nb..];
    }
}

fn satisfies(version: &str, op: &str, required: &str) -> bool {
    let cmp = version_cmp(version, required);
    match op { "" => true, "=" | "==" => cmp == Ordering::Equal, "!=" => cmp != Ordering::Equal,
        ">" => cmp == Ordering::Greater, "<" => cmp == Ordering::Less,
        ">=" => cmp != Ordering::Less, "<=" => cmp != Ordering::Greater, _ => false }
}

fn requirement(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    for op in [">=", "<=", "!=", "==", "=", ">", "<"] {
        if let Some(v) = text.strip_prefix(op) { return Some((op, v.trim())); }
    }
    if text.is_empty() { None } else { Some((">=", text)) }
}

// Parse a dependency list both with and without commas and spaces around operators.
fn requirements(text: &str) -> Option<Vec<(String, String, String)>> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if c.is_whitespace() || c == ',' {
            if !word.is_empty() { tokens.push(std::mem::take(&mut word)); }
        } else if "<>=!".contains(c) {
            if !word.is_empty() && !word.chars().all(|c| "<>=!".contains(c)) { tokens.push(std::mem::take(&mut word)); }
            word.push(c);
        } else {
            if !word.is_empty() && word.chars().all(|c| "<>=!".contains(c)) { tokens.push(std::mem::take(&mut word)); }
            word.push(c);
        }
    }
    if !word.is_empty() { tokens.push(word); }
    let mut result = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let name = tokens[i].clone(); i += 1;
        let (mut op, mut version) = (String::new(), String::new());
        if i < tokens.len() && tokens[i].starts_with(['<', '>', '=', '!']) {
            op = tokens[i].clone(); i += 1;
            version = tokens.get(i)?.clone(); i += 1;
        }
        result.push((name, op, version));
    }
    Some(result)
}

fn expand(text: &str, vars: &HashMap<String, String>, stack: &mut HashSet<String>) -> Option<String> {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        result.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let end = tail.find('}')?;
        let name = &tail[..end];
        if !stack.insert(name.to_string()) { return None; }
        result.push_str(&expand(vars.get(name).map(String::as_str).unwrap_or(""), vars, stack)?);
        stack.remove(name);
        rest = &tail[end + 1..];
    }
    result.push_str(rest);
    Some(result)
}

impl Reader {
    fn new(extra: &[String]) -> Self {
        let mut paths: Vec<PathBuf> = extra.iter().map(PathBuf::from).collect();
        if let Some(path) = std::env::var_os("PKG_CONFIG_PATH") { paths.extend(std::env::split_paths(&path).filter(|p| !p.as_os_str().is_empty())); }
        if let Some(path) = std::env::var_os("PKG_CONFIG_LIBDIR") {
            paths.extend(std::env::split_paths(&path).filter(|p| !p.as_os_str().is_empty()));
        } else {
            paths.extend(["/usr/local/lib/pkgconfig", "/usr/local/share/pkgconfig"].iter().map(PathBuf::from));
            #[cfg(target_os = "linux")]
            {
                #[cfg(target_arch = "x86_64")]
                paths.push(PathBuf::from("/usr/lib/x86_64-linux-gnu/pkgconfig"));
                #[cfg(target_arch = "aarch64")]
                paths.push(PathBuf::from("/usr/lib/aarch64-linux-gnu/pkgconfig"));
            }
            paths.extend(["/usr/lib64/pkgconfig", "/usr/lib/pkgconfig", "/usr/share/pkgconfig"].iter().map(PathBuf::from));
        }
        Self { paths, sysroot: std::env::var("PKG_CONFIG_SYSROOT_DIR").unwrap_or_else(|_| "/".to_string()),
            disable_uninstalled: std::env::var_os("PKG_CONFIG_DISABLE_UNINSTALLED").is_some(),
            allow_system_cflags: std::env::var_os("PKG_CONFIG_ALLOW_SYSTEM_CFLAGS").is_some(),
            allow_system_libs: std::env::var_os("PKG_CONFIG_ALLOW_SYSTEM_LIBS").is_some(),
            packages: HashMap::new() }
    }

    fn load(&mut self, name: &str) -> Option<()> {
        if self.packages.contains_key(name) { return Some(()); }
        // Package names must not escape the configured search path.
        if name.is_empty() || name.contains('/') || name.contains('\\') { return None; }
        let path = self.paths.iter().find_map(|dir| {
            let uninstalled = dir.join(format!("{name}-uninstalled.pc"));
            let installed = dir.join(format!("{name}.pc"));
            if !self.disable_uninstalled && uninstalled.is_file() {
                Some(uninstalled)
            } else if installed.is_file() { Some(installed) } else { None }
        })?;
        let text = std::fs::read_to_string(&path).ok()?.replace("\\\r\n", "").replace("\\\n", "");
        let mut vars = HashMap::new();
        vars.insert("pcfiledir".to_string(), path.parent()?.to_string_lossy().into_owned());
        vars.insert("pc_sysrootdir".to_string(), self.sysroot.clone());
        let mut fields = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let eq = line.find('='); let colon = line.find(':');
            if let Some(i) = eq.filter(|i| colon.is_none_or(|c| *i < c)) {
                vars.insert(line[..i].trim().to_string(), line[i+1..].trim().to_string());
            } else if let Some(i) = colon {
                fields.insert(line[..i].trim().to_string(), line[i+1..].trim().to_string());
            }
        }
        if !fields.contains_key("Name") || !fields.contains_key("Description") || !fields.contains_key("Version") { return None; }
        let expanded_vars: HashMap<String, String> = vars.iter().map(|(k, v)| Some((k.clone(), expand(v, &vars, &mut HashSet::new())?))).collect::<Option<_>>()?;
        let fields: HashMap<String, String> = fields.iter().map(|(k, v)| Some((k.clone(), expand(v, &vars, &mut HashSet::new())?))).collect::<Option<_>>()?;
        let version = fields.get("Version")?.clone();
        self.packages.insert(name.to_string(), Package { version, variables: expanded_vars, fields });
        for key in ["Requires", "Requires.private"] {
            let reqs = requirements(self.packages[name].fields.get(key).map(String::as_str).unwrap_or(""))?;
            for (dependency, op, ver) in reqs {
                self.load(&dependency)?;
                if !satisfies(&self.packages[&dependency].version, &op, &ver) { return None; }
            }
        }
        Some(())
    }

    fn sysroot_path(&self, path: &str) -> String {
        if path.starts_with('/') && !self.sysroot.is_empty() && self.sysroot != "/"
            && !path.starts_with(&format!("{}/", self.sysroot.trim_end_matches('/'))) && path != self.sysroot {
            format!("{}{}", self.sysroot.trim_end_matches('/'), path)
        } else { path.to_string() }
    }

    fn flags(&self, root: &str, static_link: bool, cflags: bool) -> Option<Vec<String>> {
        let mut order = Vec::new();
        let mut edges: HashMap<String, Vec<String>> = HashMap::new();
        fn visit(r: &Reader, name: &str, static_link: bool, cflags: bool, order: &mut Vec<String>, edges: &mut HashMap<String, Vec<String>>) -> Option<()> {
            if edges.contains_key(name) { return Some(()); }
            let p = r.packages.get(name)?;
            order.push(name.to_string());
            edges.insert(name.to_string(), Vec::new());
            let keys: &[&str] = if static_link || cflags { &["Requires", "Requires.private"] } else { &["Requires"] };
            for key in keys {
                for (dep, _, _) in requirements(p.fields.get(*key).map(String::as_str).unwrap_or(""))? {
                    if !edges[name].contains(&dep) { edges.get_mut(name)?.push(dep.clone()); }
                    visit(r, &dep, static_link, cflags, order, edges)?;
                }
            }
            Some(())
        }
        visit(self, root, static_link, cflags, &mut order, &mut edges)?;
        let mut indegree: HashMap<String, usize> = order.iter().map(|n| (n.clone(), 0)).collect();
        for children in edges.values() { for child in children { *indegree.get_mut(child)? += 1; } }
        let mut sorted: Vec<String> = Vec::new();
        while let Some(name) = order.iter().find(|name| indegree[*name] == 0 && !sorted.contains(*name)).cloned() {
            for child in &edges[&name] { *indegree.get_mut(child)? -= 1; }
            sorted.push(name);
        }
        // Cycles do not have a topological order; retain discovery order for
        // those fragments rather than looping forever.
        for name in order { if !sorted.contains(&name) { sorted.push(name); } }
        let mut flags = Vec::new();
        let keys: &[&str] = if cflags { &["Cflags"] } else if static_link { &["Libs", "Libs.private"] } else { &["Libs"] };
        for name in sorted {
            for key in keys {
                if let Some(field) = self.packages[&name].fields.get(*key) { flags.extend(crate::options::split_shell_args(field)); }
            }
        }
        let mut transformed = Vec::new();
        let mut i = 0;
        let mut in_group = false;
        while i < flags.len() {
            let mut flag = flags[i].clone();
            if flag == "-Wl,--start-group" { in_group = true; }
            if matches!(flag.as_str(), "-isystem" | "-include" | "-imacros" | "-iquote" | "-idirafter" | "-framework" | "-Xlinker") && i + 1 < flags.len() {
                let is_system = flag == "-isystem";
                transformed.push((flag, true));
                i += 1;
                let value = if is_system { self.sysroot_path(&flags[i]) } else { flags[i].clone() };
                transformed.push((value, true));
                i += 1;
                continue;
            }
            if (flag == "-I" || flag == "-L") && i + 1 < flags.len() { i += 1; flag.push_str(&flags[i]); }
            if flag.starts_with("-I/") || flag.starts_with("-L/") {
                flag = format!("{}{}", &flag[..2], self.sysroot_path(&flag[2..]));
            } else if let Some(path) = flag.strip_prefix("-isystem/") {
                flag = format!("-isystem{}", self.sysroot_path(&format!("/{path}")));
            }
            let system = (flag == "-I/usr/include" && !self.allow_system_cflags)
                || (flag == "-L/usr/lib" && !self.allow_system_libs);
            if !system { transformed.push((flag.clone(), in_group)); }
            if flag == "-Wl,--end-group" { in_group = false; }
            i += 1;
        }
        // pkgconf retains the first compiler fragment and the last library
        // fragment, except fragments inside linker groups and split -isystem.
        let mut seen = HashSet::new();
        if !cflags { transformed.reverse(); }
        transformed.retain(|(f, exempt)| *exempt || seen.insert(f.clone()));
        if !cflags { transformed.reverse(); }
        let transformed = transformed.into_iter().map(|(f, _)| f).collect();
        Some(transformed)
    }
}

pub(crate) fn version_matches(version: &str, requirements: &[String]) -> bool {
    requirements.iter().all(|req| requirement(req).is_some_and(|(op, expected)| satisfies(version, op, expected)))
}

pub(crate) fn resolve(name: &str, versions: &[String], static_link: bool, extra: &[String]) -> Option<Metadata> {
    resolve_with(Reader::new(extra), name, versions, static_link)
}

fn resolve_with(mut r: Reader, name: &str, versions: &[String], static_link: bool) -> Option<Metadata> {
    r.load(name)?;
    if !version_matches(&r.packages[name].version, versions) { return None; }
    for pkg in r.packages.values() {
        for (other, op, version) in requirements(pkg.fields.get("Conflicts").map(String::as_str).unwrap_or(""))? {
            if r.packages.get(&other).is_some_and(|p| satisfies(&p.version, &op, &version)) { return None; }
        }
    }
    let mut variables = r.packages[name].variables.clone();
    if !r.sysroot.is_empty() && r.sysroot != "/" {
        for value in variables.values_mut() {
            if value.starts_with('/') && !value.starts_with(&format!("{}/", r.sysroot.trim_end_matches('/'))) && *value != r.sysroot {
                *value = format!("{}{}", r.sysroot.trim_end_matches('/'), value);
            }
        }
    }
    variables.insert("pc_sysrootdir".to_string(), String::new());
    Some(Metadata { version: r.packages[name].version.clone(), variables, cflags: r.flags(name, static_link, true)?, libs: r.flags(name, static_link, false)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn pkgconf_differential_corpus() {
        match Command::new("pkgconf").arg("--version").output() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("SKIP pkgconf differential corpus: pkgconf is not installed");
                return;
            }
            Ok(output) => assert!(output.status.success(), "pkgconf --version failed: {output:?}"),
            Err(e) => panic!("cannot run pkgconf: {e}"),
        }
        let dir = std::env::temp_dir().join(format!("gluon-pkgconf-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(dir.join("first")).unwrap();
        std::fs::create_dir_all(dir.join("second")).unwrap();
        let first = dir.join("first"); let second = dir.join("second");
        let write = |dir: &Path, name: &str, body: &str| {
            std::fs::write(dir.join(format!("{name}.pc")), format!("Name: {name}\nDescription: test\n{body}\n")).unwrap();
        };
        write(&first, "root", "prefix=/opt/root\ncustom=${prefix}/share\nVersion: 1.02b\nRequires: public >= 1.0\nRequires.private: private = 2\nCflags: -I${prefix}/include -DROOT -isystem /opt/system -include /opt/one -include /opt/two\nLibs: -L${prefix}/lib -lroot -lcommon -framework Cocoa -framework CoreFoundation -Wl,--start-group -la -lb -la -Wl,--end-group\nLibs.private: -lhidden");
        write(&first, "public", "Version: 1.0\nCflags: -I/opt/public -DPUBLIC\nLibs: -lpublic -lcommon");
        write(&first, "private", "Version: 2\nCflags: -DPRIVATE\nLibs: -lprivate");
        write(&first, "diamond", "Version: 1\nRequires: left right\nCflags: -DDIAMOND\nLibs: -ldiamond");
        write(&first, "left", "Version: 1\nRequires: leaf\nCflags: -DLEFT\nLibs: -lleft");
        write(&first, "right", "Version: 1\nRequires: leaf\nCflags: -DRIGHT\nLibs: -lright");
        write(&first, "leaf", "Version: 1\nCflags: -DLEAF\nLibs: -lleaf");
        write(&first, "independent", "Version: 1\nRequires: deep lone\nLibs: -lindependent");
        write(&first, "deep", "Version: 1\nRequires: leaf\nLibs: -ldeep");
        write(&first, "lone", "Version: 1\nLibs: -llone");
        write(&first, "bad", "Version: 1\nRequires: absent\nLibs: -lbad");
        write(&first, "bad-private", "Version: 1\nRequires.private: absent");
        write(&first, "conflict", "Version: 1\nRequires: public\nConflicts: public >= 1\nLibs: -lconflict");
        write(&second, "root", "Version: 9\nCflags: -DWRONG\nLibs: -lwrong");
        let paths = std::env::join_paths([&first, &second]).unwrap();
        let oracle = |args: &[&str], sysroot: &str| {
            Command::new("pkgconf").args(args).env("PKG_CONFIG_PATH", &paths)
                .env("PKG_CONFIG_LIBDIR", "").env("PKG_CONFIG_SYSROOT_DIR", sysroot)
                .env_remove("PKG_CONFIG_ALLOW_SYSTEM_CFLAGS").env_remove("PKG_CONFIG_ALLOW_SYSTEM_LIBS").env_remove("PKG_CONFIG_DISABLE_UNINSTALLED")
                .output().unwrap()
        };
        let reader = |sysroot: &str| Reader { paths: vec![first.clone(), second.clone()], sysroot: sysroot.to_string(), disable_uninstalled: false, allow_system_cflags: false, allow_system_libs: false, packages: HashMap::new() };
        let mut comparisons = 0;
        for sysroot in ["", "/opt/sysroot"] {
            for static_link in [false, true] {
                let got = resolve_with(reader(sysroot), "root", &[], static_link).unwrap();
                for (flag, value) in [("--cflags", &got.cflags), ("--libs", &got.libs)] {
                    let mut args = vec![flag]; if static_link { args.push("--static"); } args.push("root");
                    let expected = oracle(&args, sysroot);
                    assert!(expected.status.success(), "{:?}", expected);
                    assert_eq!(*value, crate::options::split_shell_args(&String::from_utf8(expected.stdout).unwrap()), "{args:?}, sysroot={sysroot}");
                    comparisons += 1;
                }
            }
            let got = resolve_with(reader(sysroot), "root", &[], false).unwrap();
            for var in ["custom", "prefix", "pcfiledir", "pc_sysrootdir"] {
                let output = oracle(&["--variable", var, "root"], sysroot);
                assert!(output.status.success());
                assert_eq!(got.variables[var], String::from_utf8(output.stdout).unwrap().trim(), "{var}");
                comparisons += 1;
            }
        }
        for (name, req) in [("root", ">=1.2"), ("root", "<1.2"), ("root", "=1.02b"), ("root", ">=9"), ("root", "!=1.02b"), ("absent", ""), ("bad", ""), ("bad-private", ""), ("conflict", "")] {
            let expr = if req.is_empty() { name.to_string() } else { format!("{name} {req}") };
            let expected = oracle(&["--exists", &expr], "").status.success();
            let versions = if req.is_empty() { vec![] } else { vec![req.to_string()] };
            assert_eq!(resolve_with(reader(""), name, &versions, false).is_some(), expected, "{expr}");
            comparisons += 1;
        }
        for left in ["1", "1.0", "1.02", "1.2a", "1.2~rc1", "1.2", "1.10", "2a", "2.0"] {
            write(&first, "versioned", &format!("Version: {left}"));
            for right in ["1", "1.0", "1.2", "1.2~rc1", "1.2a", "1.10", "2"] {
                for op in ["=", "<", ">"] {
                    let req = format!("{op} {right}");
                    let expr = format!("versioned {req}");
                    assert_eq!(version_matches(left, &[req]), oracle(&["--exists", &expr], "").status.success(), "{expr} actual {left}");
                    comparisons += 1;
                }
            }
        }
        for flag in ["--cflags", "--libs"] {
            let expected = oracle(&[flag, "diamond"], "");
            let got = resolve_with(reader(""), "diamond", &[], false).unwrap();
            let actual = if flag == "--cflags" { got.cflags } else { got.libs };
            assert_eq!(actual, crate::options::split_shell_args(&String::from_utf8(expected.stdout).unwrap()));
            comparisons += 1;
        }
        let expected = oracle(&["--libs", "independent"], "");
        assert_eq!(resolve_with(reader(""), "independent", &[], false).unwrap().libs,
            crate::options::split_shell_args(&String::from_utf8(expected.stdout).unwrap()));
        comparisons += 1;
        // Swap PKG_CONFIG_PATH ordering and compare the selected version.
        let reverse = std::env::join_paths([&second, &first]).unwrap();
        let expected = Command::new("pkgconf").args(["--modversion", "root"])
            .env("PKG_CONFIG_PATH", reverse).env("PKG_CONFIG_LIBDIR", "").output().unwrap();
        let mut reversed = reader(""); reversed.paths.reverse();
        assert_eq!(resolve_with(reversed, "root", &[], false).unwrap().version,
            String::from_utf8(expected.stdout).unwrap().trim());
        comparisons += 1;
        write(&first, "uninstalled", "Version: 1");
        write(&first, "uninstalled-uninstalled", "Version: 2");
        let expected = oracle(&["--modversion", "uninstalled"], "");
        assert_eq!(resolve_with(reader(""), "uninstalled", &[], false).unwrap().version,
            String::from_utf8(expected.stdout).unwrap().trim());
        comparisons += 1;
        assert_eq!(comparisons, 219);
        eprintln!("pkgconf differential corpus: {comparisons} comparisons passed");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
