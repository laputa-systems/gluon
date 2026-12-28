/// Filesystem module: provides fs.exists, fs.is_dir, fs.is_file, etc.
use crate::objects::*;
use crate::vm::*;

pub fn register(vm: &mut VM) {
    vm.method_registry
        .insert(("module".to_string(), "fs.exists".to_string()), fs_exists);
    vm.method_registry
        .insert(("module".to_string(), "fs.is_dir".to_string()), fs_is_dir);
    vm.method_registry
        .insert(("module".to_string(), "fs.is_file".to_string()), fs_is_file);
    vm.method_registry.insert(
        ("module".to_string(), "fs.is_symlink".to_string()),
        fs_is_symlink,
    );
    vm.method_registry.insert(
        ("module".to_string(), "fs.is_absolute".to_string()),
        fs_is_absolute,
    );
    vm.method_registry
        .insert(("module".to_string(), "fs.read".to_string()), fs_read);
    vm.method_registry
        .insert(("module".to_string(), "fs.hash".to_string()), fs_hash);
    vm.method_registry
        .insert(("module".to_string(), "fs.size".to_string()), fs_size);
    vm.method_registry
        .insert(("module".to_string(), "fs.name".to_string()), fs_name);
    vm.method_registry
        .insert(("module".to_string(), "fs.stem".to_string()), fs_stem);
    vm.method_registry
        .insert(("module".to_string(), "fs.parent".to_string()), fs_parent);
    vm.method_registry
        .insert(("module".to_string(), "fs.suffix".to_string()), fs_suffix);
    vm.method_registry.insert(
        ("module".to_string(), "fs.replace_suffix".to_string()),
        fs_replace_suffix,
    );
    vm.method_registry.insert(
        ("module".to_string(), "fs.copyfile".to_string()),
        fs_copyfile,
    );
    vm.method_registry.insert(
        ("module".to_string(), "fs.as_posix".to_string()),
        fs_as_posix,
    );
    vm.method_registry.insert(
        ("module".to_string(), "fs.expanduser".to_string()),
        fs_expanduser,
    );
    vm.method_registry.insert(
        ("module".to_string(), "fs.relative_to".to_string()),
        fs_relative_to,
    );
    vm.method_registry.insert(
        ("module".to_string(), "fs.is_samepath".to_string()),
        fs_is_samepath,
    );
}

/// The absolute path of the first argument.
fn absolute_path(vm: &VM, args: &[CallArg]) -> Result<std::path::PathBuf, String> {
    let argument = VM::get_positional_args(args)
        .first()
        .copied()
        .ok_or("fs method requires at least one argument")?;
    let path = match argument {
        Object::String(path) => resolve_to_full_path(vm, &Object::String(expand_user(path)))?,
        other => resolve_to_full_path(vm, other)?,
    };
    Ok(path.into())
}

fn expand_user(path: &str) -> String {
    match (path.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(home)) if rest.is_empty() || rest.starts_with('/') => {
            format!("{}{rest}", home.trim_end_matches('/'))
        }
        _ => path.to_string(),
    }
}

/// Split a path at its last slash, as Python's `posixpath.split`.
fn split_path(path: &str) -> (&str, &str) {
    let (head, name) = path.split_at(path.rfind('/').map_or(0, |slash| slash + 1));
    let trimmed = head.trim_end_matches('/');
    (if trimmed.is_empty() { head } else { trimmed }, name)
}

/// Split a path before the dot of its suffix. Dots that a name starts with do
/// not start a suffix.
fn split_suffix(path: &str) -> (&str, &str) {
    let (_, name) = split_path(path);
    let stem = name.trim_start_matches('.');
    let suffix = stem.rfind('.').map_or(0, |dot| stem.len() - dot);
    path.split_at(path.len() - suffix)
}

/// Extract a path string from various Meson object types.
/// Handles String, File, BuildTarget, CustomTarget, and CustomTargetIndex.
fn object_to_path_str(obj: &Object) -> Result<String, String> {
    match obj {
        Object::String(s) => Ok(s.clone()),
        Object::File(f) => Ok(join_paths(&[&f.subdir, &f.path])),
        Object::Array(arr) => {
            // files() returns an array; unwrap to the first File element
            if let Some(first) = arr.first() {
                object_to_path_str(first)
            } else {
                Err("fs method: empty array argument".to_string())
            }
        }
        Object::BuildTarget(t) => {
            Ok(join_paths(&[&t.subdir, t.outputs.first().unwrap_or(&t.name)]))
        }
        Object::CustomTarget(ct) => {
            Ok(join_paths(&[&ct.subdir, ct.outputs.first().unwrap_or(&ct.name)]))
        }
        Object::CustomTargetIndex(ct, idx) => {
            if let Some(output) = ct.outputs.get(*idx) {
                Ok(join_paths(&[&ct.subdir, output]))
            } else {
                Err(format!("Custom target index {} out of bounds", idx))
            }
        }
        _ => Err(format!(
            "fs method requires a string, file, or target argument, got {}",
            obj.type_name()
        )),
    }
}

fn get_path_arg(args: &[CallArg]) -> Result<String, String> {
    let positional = VM::get_positional_args(args);
    match positional.first() {
        Some(obj) => object_to_path_str(obj),
        None => Err("fs method requires at least one argument".to_string()),
    }
}

fn fs_exists(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    Ok(Object::Bool(absolute_path(vm, args)?.exists()))
}

fn fs_is_dir(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    Ok(Object::Bool(absolute_path(vm, args)?.is_dir()))
}

fn fs_is_file(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    Ok(Object::Bool(absolute_path(vm, args)?.is_file()))
}

fn fs_is_symlink(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let full = absolute_path(vm, args)?;
    Ok(Object::Bool(
        full.symlink_metadata()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false),
    ))
}

fn fs_is_absolute(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let path_str = get_path_arg(args)?;
    Ok(Object::Bool(std::path::Path::new(&path_str).is_absolute()))
}

fn fs_read(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let full = absolute_path(vm, args)?;
    let path_str = get_path_arg(args)?;
    vm.add_definition_file(&full);
    let encoding = VM::get_arg_str(args, "encoding", 1).unwrap_or("utf-8");

    let text = if encoding == "utf-16" {
        // Read raw bytes and decode as UTF-16
        let data =
            std::fs::read(&full).map_err(|_| format!("File {} does not exist.", path_str))?;
        // Detect BOM and decode accordingly
        if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xFE {
            // UTF-16 LE with BOM
            let u16_data: Vec<u16> = data[2..]
                .as_chunks::<2>().0.iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u16_data)
                .map_err(|e| format!("fs.read: UTF-16 decode error: {}", e))?
        } else if data.len() >= 2 && data[0] == 0xFE && data[1] == 0xFF {
            // UTF-16 BE with BOM
            let u16_data: Vec<u16> = data[2..]
                .as_chunks::<2>().0.iter()
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u16_data)
                .map_err(|e| format!("fs.read: UTF-16 decode error: {}", e))?
        } else {
            // No BOM, assume LE
            let u16_data: Vec<u16> = data
                .as_chunks::<2>().0.iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u16_data)
                .map_err(|e| format!("fs.read: UTF-16 decode error: {}", e))?
        }
    } else {
        std::fs::read_to_string(&full).map_err(|_| format!("File {} does not exist.", path_str))?
    };

    // Python reads every kind of line end as a newline.
    Ok(Object::String(text.replace("\r\n", "\n").replace('\r', "\n")))
}

fn fs_hash(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let full = absolute_path(vm, args)?;
    let positional = VM::get_positional_args(args);
    let algorithm = match positional.get(1) {
        Some(Object::String(s)) => s.as_str(),
        _ => "sha256",
    };
    let file = std::fs::File::open(&full)
        .map_err(|e| format!("fs.hash: cannot read '{}': {}", full.display(), e))?;
    let algorithm = crate::file_hash::Algorithm::parse(algorithm)
        .ok_or_else(|| format!("fs.hash: unsupported algorithm '{}'", algorithm))?;
    algorithm.digest(file)
        .map(Object::String)
        .map_err(|e| format!("fs.hash: cannot read '{}': {}", full.display(), e))
}

fn fs_size(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let full = absolute_path(vm, args)?;
    let meta = std::fs::metadata(&full)
        .map_err(|e| format!("fs.size: cannot stat '{}': {}", full.display(), e))?;
    Ok(Object::Int(meta.len() as i64))
}

fn fs_name(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let path_str = get_path_arg(args)?;
    Ok(Object::String(split_path(&path_str).1.to_string()))
}

fn fs_stem(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let path_str = get_path_arg(args)?;
    let (_, name) = split_path(&path_str);
    Ok(Object::String(split_suffix(name).0.to_string()))
}

fn fs_parent(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let path_str = get_path_arg(args)?;
    let (parent, _) = split_path(&path_str);
    Ok(Object::String(if parent.is_empty() { "." } else { parent }.to_string()))
}

fn fs_suffix(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let path_str = get_path_arg(args)?;
    Ok(Object::String(split_suffix(&path_str).1.to_string()))
}

fn fs_replace_suffix(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);
    let path_str = match positional.first() {
        Some(obj) => object_to_path_str(obj)?,
        None => return Err("fs.replace_suffix: requires at least one argument".to_string()),
    };
    let new_suffix = match positional.get(1) {
        Some(Object::String(s)) => s.clone(),
        _ => return Err("fs.replace_suffix: second argument must be a string".to_string()),
    };
    if !new_suffix.is_empty() && !new_suffix.starts_with('.') {
        return Err(format!("fs.replace_suffix: invalid suffix '{new_suffix}'"));
    }
    Ok(Object::String(format!("{}{new_suffix}", split_suffix(&path_str).0)))
}

fn fs_copyfile(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);
    let src = match positional.first() {
        Some(Object::String(s)) => s.clone(),
        Some(Object::File(f)) => {
            if f.is_built {
                if f.subdir.is_empty() {
                    format!("{}/{}", vm.build_root, f.path)
                } else {
                    format!("{}/{}/{}", vm.build_root, f.subdir, f.path)
                }
            } else if f.subdir.is_empty() {
                format!("{}/{}", vm.source_root, f.path)
            } else {
                format!("{}/{}/{}", vm.source_root, f.subdir, f.path)
            }
        }
        _ => return Err("fs.copyfile: first argument must be a string or file".to_string()),
    };
    let dest_name = match positional.get(1) {
        Some(Object::String(s)) => s.clone(),
        _ => {
            // Default: same filename in build dir
            std::path::Path::new(&src)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(src.clone())
        }
    };
    let install = VM::get_arg_bool(args, "install", false);
    let install_dir = VM::get_arg_str(args, "install_dir", 99).map(|s| s.to_string());
    let install_mode = crate::builtins::functions::get_install_mode(
        args, install && install_dir.as_ref().is_some_and(|dir| !dir.is_empty()),
    )?;

    // Register as a custom target that copies the file
    let id = format!("copyfile_{}", dest_name.replace('/', "_"));
    let ct = CustomTargetRef {
        name: dest_name.clone(),
        id: id.clone(),
        outputs: vec![dest_name.clone()],
        subdir: vm.current_subdir.clone(),
    };

    vm.build_data.custom_targets.push(CustomTarget {
        name: dest_name.clone(),
        id,
        command: [crate::cli::meson_invocation(), vec![
            "--internal".to_string(),
            "copy".to_string(),
            "@INPUT@".to_string(),
            "@OUTPUT@".to_string(),
        ]].concat(),
        input: vec![src],
        output: vec![dest_name],
        depends: Vec::new(),
        depend_files: Vec::new(),
        depfile: None,
        capture: false,
        feed: false,
        install,
        install_dir: install_dir.into_iter().collect(),
        install_mode,
        install_tag: vec![VM::get_arg_str(args, "install_tag", usize::MAX).map(String::from)],
        subproject: vm.subproject_name.clone(),
        build_by_default: true,
        build_always_stale: false,
        env: Vec::new(),
        subdir: vm.current_subdir.clone(),
    });

    Ok(Object::CustomTarget(ct))
}

fn fs_as_posix(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let path_str = get_path_arg(args)?;
    Ok(Object::String(path_str.replace('\\', "/")))
}

fn fs_expanduser(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let path_str = get_path_arg(args)?;
    Ok(Object::String(expand_user(&path_str)))
}

fn fs_relative_to(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);
    let path_str = match positional.first() {
        Some(obj) => resolve_to_full_path(vm, obj)?,
        _ => return Err("fs.relative_to: first argument required".to_string()),
    };
    let base_str = match positional.get(1) {
        Some(obj) => resolve_to_full_path(vm, obj)?,
        _ => return Err("fs.relative_to: second argument required".to_string()),
    };

    Ok(Object::String(relative_path(path_str.as_ref(), base_str.as_ref())))
}

/// The way from `base` to `path`, by their text alone.
pub fn relative_path(path: &std::path::Path, base: &std::path::Path) -> String {
    let (path, base) = (normalize_path(path), normalize_path(base));
    let common = path.components().zip(base.components()).take_while(|(a, b)| a == b).count();
    let mut result: std::path::PathBuf = base.components().skip(common).map(|_| "..").collect();
    result.extend(path.components().skip(common));
    if result.as_os_str().is_empty() {
        result.push(".");
    }
    result.to_string_lossy().into_owned()
}

/// Resolve a Meson object to a full filesystem path for is_samepath / relative_to.
fn resolve_to_full_path(vm: &VM, obj: &Object) -> Result<String, String> {
    match obj {
        Object::Array(arr) => {
            // files() returns an array; unwrap to the first element
            if let Some(first) = arr.first() {
                resolve_to_full_path(vm, first)
            } else {
                Err("fs method: empty array argument".to_string())
            }
        }
        Object::String(s) => {
            let p = std::path::Path::new(s);
            if p.is_absolute() {
                Ok(s.clone())
            } else if vm.current_subdir.is_empty() {
                Ok(format!("{}/{}", vm.source_root, s))
            } else {
                Ok(format!("{}/{}/{}", vm.source_root, vm.current_subdir, s))
            }
        }
        Object::File(f) => {
            let base = if f.is_built {
                &vm.build_root
            } else {
                &vm.source_root
            };
            if f.subdir.is_empty() {
                Ok(format!("{}/{}", base, f.path))
            } else {
                Ok(format!("{}/{}/{}", base, f.subdir, f.path))
            }
        }
        Object::BuildTarget(t) => {
            let output = t.outputs.first().map(|s| s.as_str()).unwrap_or(&t.name);
            if t.subdir.is_empty() {
                Ok(format!("{}/{}", vm.build_root, output))
            } else {
                Ok(format!("{}/{}/{}", vm.build_root, t.subdir, output))
            }
        }
        Object::CustomTarget(ct) => {
            let output = ct.outputs.first().map(|s| s.as_str()).unwrap_or(&ct.name);
            if ct.subdir.is_empty() {
                Ok(format!("{}/{}", vm.build_root, output))
            } else {
                Ok(format!("{}/{}/{}", vm.build_root, ct.subdir, output))
            }
        }
        Object::CustomTargetIndex(ct, idx) => {
            let output = ct.outputs.get(*idx).map(|s| s.as_str()).unwrap_or(&ct.name);
            if ct.subdir.is_empty() {
                Ok(format!("{}/{}", vm.build_root, output))
            } else {
                Ok(format!("{}/{}/{}", vm.build_root, ct.subdir, output))
            }
        }
        _ => Err(format!(
            "fs method: unsupported argument type: {}",
            obj.type_name()
        )),
    }
}

/// Normalize a path by resolving `.` and `..` components without touching the filesystem.
fn normalize_path(p: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut parts = Vec::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            Component::CurDir => {}
            other => parts.push(other),
        }
    }
    parts.iter().collect()
}

fn fs_is_samepath(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);
    let path1_str = match positional.first() {
        Some(obj) => resolve_to_full_path(vm, obj)?,
        _ => return Err("fs.is_samepath: first argument required".to_string()),
    };
    let path2_str = match positional.get(1) {
        Some(obj) => resolve_to_full_path(vm, obj)?,
        _ => return Err("fs.is_samepath: second argument required".to_string()),
    };

    let path1 = std::path::Path::new(&path1_str);
    let path2 = std::path::Path::new(&path2_str);

    // A path that does not exist is the same as none.
    let same = match (std::fs::canonicalize(path1), std::fs::canonicalize(path2)) {
        (Ok(path1), Ok(path2)) => path1 == path2,
        _ => false,
    };
    Ok(Object::Bool(same))
}
