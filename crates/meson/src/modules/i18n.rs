/// Internationalization module: merge_file, gettext.
use crate::builtins::functions::{resolve_command_program, resolved_file_path};
use crate::objects::*;
use crate::vm::*;
use std::io::ErrorKind;
use std::path::Path;

pub fn register(vm: &mut VM) {
    vm.method_registry.insert(
        ("module".to_string(), "i18n.merge_file".to_string()),
        i18n_merge_file,
    );
    vm.method_registry.insert(
        ("module".to_string(), "i18n.gettext".to_string()),
        i18n_gettext,
    );
}

fn i18n_merge_file(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);

    let output = match positional.first() {
        Some(Object::String(s)) => s.clone(),
        _ => VM::get_arg_str(args, "output", 0)
            .ok_or("i18n.merge_file: 'output' is required")?
            .to_string(),
    };

    let input = match VM::get_arg_value(args, "input") {
        Some(Object::String(s)) => vec![s.clone()],
        Some(Object::File(f)) => vec![resolved_file_path(vm, f)],
        Some(Object::Array(arr)) => arr
            .iter()
            .filter_map(|o| match o {
                Object::String(s) => Some(s.clone()),
                Object::File(f) => Some(resolved_file_path(vm, f)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };

    let po_dir = VM::get_arg_str(args, "po_dir", 99)
        .unwrap_or("po")
        .to_string();
    let _data_dirs = VM::get_arg_string_array(args, "data_dirs");
    let file_type = VM::get_arg_str(args, "type", 99)
        .unwrap_or("xml")
        .to_string();
    let install = VM::get_arg_bool(args, "install", false);
    let install_dir = VM::get_arg_str(args, "install_dir", 99).map(|s| s.to_string());
    let install_tag = VM::get_arg_str(args, "install_tag", 99).map(|s| s.to_string());

    let mut command = vec![
        "msgfmt".to_string(),
        format!("--{}", file_type),
        "-d".to_string(),
        po_dir.clone(),
        "--template".to_string(),
        "@INPUT@".to_string(),
        "-o".to_string(),
        "@OUTPUT@".to_string(),
    ];

    let id = format!("i18n_merge_{}", output.replace('/', "_"));
    let ct = CustomTargetRef {
        name: output.clone(),
        id: id.clone(),
        outputs: vec![output.clone()],
        subdir: vm.current_subdir.clone(),
    };

    vm.build_data.custom_targets.push(CustomTarget {
        name: output.clone(),
        id,
        command,
        input,
        output: vec![output],
        depends: Vec::new(),
        depend_files: Vec::new(),
        depfile: None,
        capture: false,
        feed: false,
        install,
        install_dir: install_dir.into_iter().collect(),
        install_mode: None,
        install_tag: install_tag.into_iter().map(Some).collect(),
        subproject: vm.subproject_name.clone(),
        build_by_default: true,
        build_always_stale: false,
        env: std::collections::HashMap::new(),
        subdir: vm.current_subdir.clone(),
    });

    Ok(Object::CustomTarget(ct))
}

fn i18n_gettext(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);

    let package_name = match positional.first() {
        Some(Object::String(s)) => s.clone(),
        _ => return Err("i18n.gettext: first argument must be a package name".to_string()),
    };

    let source_dir = Path::new(&vm.source_root).join(&vm.current_subdir);
    let msgfmt = match resolve_command_program(vm, "msgfmt") {
        Ok(Object::ExternalProgram(program)) => program.path,
        Ok(Object::File(file)) => resolved_file_path(vm, &file),
        _ => {
            eprintln!("WARNING: Gettext not found, all translation (po) targets will be ignored.");
            return Ok(Object::None);
        }
    };
    let args_list = VM::get_arg_string_array(args, "args");
    let msgfmt_args = VM::get_arg_string_array(args, "msgfmt_args");
    let _data_dirs = VM::get_arg_string_array(args, "data_dirs");
    let mut languages = VM::get_arg_string_array(args, "languages");
    if languages.is_empty() {
        let linguas = source_dir.join("LINGUAS");
        match std::fs::read_to_string(&linguas) {
            Ok(text) => {
                languages = text.lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty() && !line.starts_with('#'))
                    .flat_map(str::split_whitespace)
                    .map(str::to_string)
                    .collect();
            }
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::PermissionDenied) => {
                eprintln!("Could not find file LINGUAS in {}", source_dir.display());
            }
            Err(error) => return Err(format!("i18n.gettext: cannot read {}: {error}", linguas.display())),
        }
    }
    let install = VM::get_arg_bool(args, "install", true);
    let install_dir = VM::get_arg_str(args, "install_dir", 99)
        .filter(|dir| !dir.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| crate::options::builtin_string(&vm.options, "localedir"));
    let _preset = VM::get_arg_str(args, "preset", 99).map(|s| s.to_string());

    // The locale and domain become path components in both the build and
    // install trees. Refuse path-like names instead of making a new path.
    for name in std::iter::once(&package_name).chain(languages.iter()) {
        if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
            return Err(format!("i18n.gettext: unsupported locale or domain name {name:?}"));
        }
    }

    // Create pot file target
    let pot_file = format!("{}.pot", package_name);
    let pot_id = format!("i18n_pot_{}", package_name);

    let mut pot_command = vec![
        "xgettext".to_string(),
        "--package-name".to_string(),
        package_name.clone(),
    ];
    pot_command.extend(args_list);
    pot_command.push("-o".to_string());
    pot_command.push("@OUTPUT@".to_string());

    vm.build_data.custom_targets.push(CustomTarget {
        name: format!("{}-pot", package_name),
        id: pot_id.clone(),
        command: pot_command,
        input: Vec::new(),
        output: vec![pot_file.clone()],
        depends: Vec::new(),
        depend_files: Vec::new(),
        depfile: None,
        capture: false,
        feed: false,
        install: false,
        install_dir: Vec::new(),
        install_mode: None,
        install_tag: Vec::new(),
        subproject: vm.subproject_name.clone(),
        build_by_default: false,
        build_always_stale: true,
        env: std::collections::HashMap::new(),
        subdir: vm.current_subdir.clone(),
    });

    // Create update-po target
    let updatepo_id = format!("i18n_updatepo_{}", package_name);
    vm.build_data.custom_targets.push(CustomTarget {
        name: format!("{}-update-po", package_name),
        id: updatepo_id,
        command: vec![
            "msgmerge".to_string(),
            "--update".to_string(),
            "@INPUT@".to_string(),
            pot_file,
        ],
        input: Vec::new(),
        output: vec![format!("{}-update-po", package_name)],
        depends: Vec::new(),
        depend_files: Vec::new(),
        depfile: None,
        capture: false,
        feed: false,
        install: false,
        install_dir: Vec::new(),
        install_mode: None,
        install_tag: Vec::new(),
        subproject: vm.subproject_name.clone(),
        build_by_default: false,
        build_always_stale: true,
        env: std::collections::HashMap::new(),
        subdir: vm.current_subdir.clone(),
    });

    // For each language, compile .mo files
    let mut compiled = Vec::new();
    for lang in &languages {
        let po_file = source_dir.join(format!("{lang}.po"));
        if !po_file.is_file() {
            return Err(format!("i18n.gettext: file {} does not exist", po_file.display()));
        }
        let input = po_file.to_str().ok_or("i18n.gettext: translation path is not UTF-8")?;
        let locale_dir = format!("{lang}/LC_MESSAGES");
        let subdir = if vm.current_subdir.is_empty() {
            locale_dir.clone()
        } else {
            format!("{}/{}", vm.current_subdir, locale_dir)
        };
        // Separate build directories let every installed file use the gettext
        // domain name, even when several languages belong to the same domain.
        let mut command = vec![msgfmt.clone(), "-o".to_string(), "@OUTPUT@".to_string(), "@INPUT@".to_string()];
        command.extend(msgfmt_args.iter().cloned());
        let target = CustomTargetRef {
            name: format!("{package_name}-{lang}.mo"),
            id: format!("custom_target:{package_name}-{lang}.mo@{subdir}"),
            outputs: vec![format!("{package_name}.mo")],
            subdir: subdir.clone(),
        };
        vm.build_data.custom_targets.push(CustomTarget {
            name: target.name.clone(),
            id: target.id.clone(),
            command,
            input: vec![input.to_string()],
            output: target.outputs.clone(),
            depends: Vec::new(),
            depend_files: Vec::new(),
            depfile: None,
            capture: false,
            feed: false,
            install,
            install_dir: vec![crate::options::join_install_path(&install_dir, &locale_dir)],
            install_mode: None,
            install_tag: vec![Some("i18n".to_string())],
            subproject: vm.subproject_name.clone(),
            build_by_default: install,
            build_always_stale: false,
            env: std::collections::HashMap::new(),
            subdir,
        });
        compiled.push(Object::CustomTarget(target));
    }

    // Meson also returns the two targets for translators.
    Ok(Object::Array(vec![Object::Array(compiled), Object::None, Object::None]))
}
