/// Internationalization module: merge_file, gettext.
use crate::builtins::functions::{builtin_custom_target, record_run_target, resolve_command_program, resolved_file_path};
use crate::modules::fs::relative_path;
use crate::objects::*;
use crate::vm::*;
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

/// Give a file the translations of its texts.
fn i18n_merge_file(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let output = VM::get_arg_str(args, "output", usize::MAX).ok_or("i18n.merge_file: \"output\" is required")?;
    let input = VM::get_arg_value(args, "input").ok_or("i18n.merge_file: \"input\" is required")?;
    let po_dir = VM::get_arg_str(args, "po_dir", usize::MAX).ok_or("i18n.merge_file: \"po_dir\" is required")?;
    let file_type = VM::get_arg_str(args, "type", usize::MAX).unwrap_or("xml");
    if !matches!(file_type, "xml" | "desktop") {
        return Err(format!("i18n.merge_file: \"type\" must be one of xml, desktop, not {file_type}"));
    }
    let install = VM::get_arg_bool(args, "install", false);
    if install && VM::get_arg_str(args, "install_dir", usize::MAX).is_none() {
        return Err("i18n.merge_file: \"install_dir\" keyword argument must be set when \"install\" is true.".to_string());
    }

    let source_dir = Path::new(&vm.source_root).join(&vm.current_subdir);
    let msgfmt = resolve_command_program(vm, "msgfmt")?;
    let mut command = vec![msgfmt];
    let words = [
        format!("--{file_type}"),
        "-d".to_string(),
        relative_path(&source_dir.join(po_dir), Path::new(&vm.build_root)),
        "--template".to_string(),
        "@INPUT@".to_string(),
        "-o".to_string(),
        "@OUTPUT@".to_string(),
    ];
    command.extend(words.into_iter().chain(VM::get_arg_string_array(args, "args")).map(Object::String));
    let build_by_default = VM::get_arg_bool(args, "build_by_default", install);
    let mut call = vec![
        CallArg { name: None, value: Object::String(output.to_string()) },
        CallArg { name: Some("output".to_string()), value: Object::String(output.to_string()) },
        CallArg { name: Some("input".to_string()), value: input.clone() },
        CallArg { name: Some("command".to_string()), value: Object::Array(command) },
        CallArg { name: Some("build_by_default".to_string()), value: Object::Bool(build_by_default) },
    ];
    let data_dirs = VM::get_arg_string_array(args, "data_dirs");
    if !data_dirs.is_empty() {
        let paths: Vec<String> = data_dirs.iter().map(|dir| source_dir.join(dir).to_string_lossy().into_owned()).collect();
        let variable = Object::String(format!("GETTEXTDATADIRS={}", paths.join(":")));
        call.push(CallArg { name: Some("env".to_string()), value: Object::Array(vec![variable]) });
    }
    call.extend(args.iter().filter(|arg| matches!(arg.name.as_deref(), Some("install" | "install_dir" | "install_tag"))).cloned());
    builtin_custom_target(vm, &call)
}

/// What `preset: 'glib'` makes xgettext look for.
const GLIB_ARGS: &[&str] = &[
    "--from-code=UTF-8", "--add-comments", "--keyword=_", "--keyword=N_", "--keyword=C_:1c,2", "--keyword=NC_:1c,2",
    "--keyword=g_dcgettext:2", "--keyword=g_dngettext:2,3", "--keyword=g_dpgettext2:2c,3",
    "--flag=N_:1:pass-c-format", "--flag=C_:2:pass-c-format", "--flag=NC_:2:pass-c-format",
    "--flag=g_dngettext:2:pass-c-format", "--flag=g_strdup_printf:1:c-format", "--flag=g_string_printf:2:c-format",
    "--flag=g_string_append_printf:2:c-format", "--flag=g_error_new:3:c-format", "--flag=g_set_error:4:c-format",
    "--flag=g_markup_printf_escaped:1:c-format", "--flag=g_log:3:c-format", "--flag=g_print:1:c-format",
    "--flag=g_printerr:1:c-format", "--flag=g_printf:1:c-format", "--flag=g_fprintf:2:c-format",
    "--flag=g_sprintf:2:c-format", "--flag=g_snprintf:3:c-format",
];

fn i18n_gettext(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);

    let package_name = match positional.first() {
        Some(Object::String(s)) => s.clone(),
        _ => return Err("i18n.gettext: first argument must be a package name".to_string()),
    };

    let source_dir = Path::new(&vm.source_root).join(&vm.current_subdir);
    let mut args_list: Vec<String> = match VM::get_arg_str(args, "preset", usize::MAX) {
        None => Vec::new(),
        Some("glib") => GLIB_ARGS.iter().map(|arg| arg.to_string()).collect(),
        Some(other) => return Err(format!("i18n.gettext: \"preset\" must be one of glib, not {other}")),
    };
    let Some(msgfmt) = gettext_program(vm, "msgfmt") else {
        eprintln!("WARNING: Gettext not found, all translation (po) targets will be ignored.");
        return Ok(Object::None);
    };
    for arg in VM::get_arg_string_array(args, "args") {
        if !args_list.contains(&arg) {
            args_list.push(arg);
        }
    }
    let msgfmt_args = VM::get_arg_string_array(args, "msgfmt_args");
    let data_dirs = VM::get_arg_string_array(args, "data_dirs");
    let explicit_languages = VM::get_arg_string_array(args, "languages");
    let languages = if explicit_languages.is_empty() {
        crate::internal::gettext_languages(&source_dir)?
    } else {
        explicit_languages.clone()
    };
    let install = VM::get_arg_bool(args, "install", true);
    let install_dir = VM::get_arg_str(args, "install_dir", 99)
        .filter(|dir| !dir.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| crate::options::builtin_string(&vm.options, "localedir"));

    // The locale and domain become path components in both the build and
    // install trees. Refuse path-like names instead of making a new path.
    for name in std::iter::once(&package_name).chain(languages.iter()) {
        crate::internal::validate_gettext_name(name)?;
    }

    let project_root = vm.project_source_dir();
    let source_path = source_dir.to_str().ok_or("i18n.gettext: source path is not UTF-8")?;
    let data_dirs = std::env::join_paths(data_dirs.iter().map(|dir| source_dir.join(dir)))
        .map_err(|e| format!("i18n.gettext: invalid data_dirs: {e}"))?;
    let data_dirs = data_dirs.into_string().map_err(|_| "i18n.gettext: data_dirs is not UTF-8")?;
    let mut command = crate::cli::meson_invocation();
    command.extend([cli_long_internal!().to_string(), cli_command_gettext!().to_string()]);
    let command_for = |mode: &str| {
        let mut invocation = command.clone();
        invocation.extend([
            mode.to_string(), package_name.clone(), source_path.to_string(), project_root.clone(),
            gettext_program(vm, "xgettext").unwrap_or_else(|| "xgettext".to_string()),
            gettext_program(vm, "msgmerge").unwrap_or_else(|| "msgmerge".to_string()),
            gettext_program(vm, "msginit").unwrap_or_else(|| "msginit".to_string()),
            data_dirs.clone(), explicit_languages.len().to_string(),
        ]);
        invocation.extend(explicit_languages.iter().cloned());
        invocation.push("--".to_string());
        invocation.extend(args_list.iter().cloned());
        invocation
    };
    let pot_command = command_for("pot");
    let update_command = command_for("update-po");
    let pot = record_run_target(vm, format!("{package_name}-pot"), pot_command, Vec::new(), Default::default());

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
        vm.build_data.record_custom_target(CustomTarget {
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
            env: Vec::new(),
            subdir,
        });
        compiled.push(Object::CustomTarget(target));
    }

    record_run_target(vm, format!("{package_name}-gmo"), Vec::new(), compiled.clone(), Default::default());
    let update = record_run_target(vm, format!("{package_name}-update-po"), update_command, Vec::new(), Default::default());
    Ok(Object::Array(vec![Object::Array(compiled), pot, update]))
}

fn gettext_program(vm: &VM, name: &str) -> Option<String> {
    match resolve_command_program(vm, name) {
        Ok(Object::ExternalProgram(program)) => Some(program.path),
        Ok(Object::File(file)) => Some(resolved_file_path(vm, &file)),
        _ => None,
    }
}
