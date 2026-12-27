/// GNOME module: the tools of GLib that write C code, and what an installation
/// has to bring up to date.
///
/// The commands are those of Meson 1.12 for GLib 2.56 and later.
use crate::builtins::functions::{builtin_custom_target, flatten_objects, resolve_command_program};
use crate::dependencies::PkgConfig;
use crate::modules::fs::relative_path;
use crate::objects::*;
use crate::vm::*;
use std::path::Path;

pub fn register(vm: &mut VM) {
    let methods: [(&str, MethodFn); 8] = [
        ("compile_resources", compile_resources),
        ("compile_schemas", compile_schemas),
        ("gdbus_codegen", gdbus_codegen),
        ("genmarshal", genmarshal),
        ("gtkdoc_html_dir", gtkdoc_html_dir),
        ("mkenums", mkenums),
        ("mkenums_simple", mkenums_simple),
        ("post_install", post_install),
    ];
    for (name, method) in methods {
        vm.method_registry.insert(("module".to_string(), format!("gnome.{name}")), method);
    }
}

/// One of the tools of GLib. Its package says where it is, if nothing overrides it.
fn find_tool(vm: &VM, name: &str) -> Result<Object, String> {
    if !vm.build_data.find_program_overrides.contains_key(name) {
        let package = if name.contains("genmarshal") || name.contains("mkenums") { "glib-2.0" } else { "gio-2.0" };
        let path = PkgConfig::find(vm, true).and_then(|tool| tool.variable(package, &name.replace('-', "_"), &[]));
        if let Some(path) = path.filter(|path| Path::new(path).is_file()) {
            return Ok(Object::ExternalProgram(ExternalProgramData { name: name.to_string(), path, found: true, version: None }));
        }
    }
    resolve_command_program(vm, name)
}

fn first_name(args: &[CallArg], method: &str) -> Result<String, String> {
    match VM::get_positional_args(args).first() {
        Some(Object::String(name)) => Ok(name.clone()),
        _ => Err(format!("gnome.{method}: the first argument must be a name")),
    }
}

fn text(value: &str) -> Object {
    Object::String(value.to_string())
}

fn texts(values: &[&str]) -> Vec<Object> {
    values.iter().map(|value| text(value)).collect()
}

/// An argument that is a list or stands for one.
fn list(args: &[CallArg], name: &str) -> Vec<Object> {
    let mut items = Vec::new();
    if let Some(value) = VM::get_arg_value(args, name) {
        flatten_objects(value, &mut items);
    }
    items
}

fn string<'a>(args: &'a [CallArg], name: &str) -> Option<&'a str> {
    VM::get_arg_str(args, name, usize::MAX)
}

/// `--name value` for each of the arguments that is given.
fn options(args: &[CallArg], names: &[&str]) -> Vec<Object> {
    names
        .iter()
        .filter_map(|name| Some([text(&format!("--{}", name.replace('_', "-"))), text(string(args, name).filter(|value| !value.is_empty())?)]))
        .flatten()
        .collect()
}

/// A call of custom_target() under construction.
struct Target(Vec<CallArg>);

impl Target {
    fn new(name: &str, outputs: &[String], inputs: Vec<Object>, command: Vec<Object>) -> Self {
        let outputs = outputs.iter().cloned().map(Object::String).collect();
        Self(vec![CallArg { name: None, value: text(name) }])
            .with("output", Object::Array(outputs))
            .with("input", Object::Array(inputs))
            .with("command", Object::Array(command))
    }

    fn with(mut self, name: &str, value: Object) -> Self {
        self.0.push(CallArg { name: Some(name.to_string()), value });
        self
    }

    /// Install it if `install` is set, by default with the headers.
    fn installed(self, vm: &VM, args: &[CallArg], install: &str, tag: &str) -> Self {
        let default = crate::options::builtin_string(&vm.options, "includedir");
        let directory = string(args, "install_dir").filter(|directory| !directory.is_empty()).unwrap_or(&default);
        self.with("install", Object::Bool(VM::get_arg_bool(args, install, false)))
            .with("install_dir", text(directory))
            .with("install_tag", text(tag))
    }

    fn add(self, vm: &mut VM) -> Result<Object, String> {
        builtin_custom_target(vm, &self.0)
    }
}

/// The way from the build directory to a directory below the current source directory.
fn source_directory(vm: &VM, directory: &str) -> String {
    let directory = join_paths(&[&vm.source_root, &vm.current_subdir, directory]);
    relative_path(Path::new(&directory), Path::new(&vm.build_root))
}

fn compile_resources(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let name = first_name(args, "compile_resources")?;
    let input = match VM::get_positional_args(args).get(1) {
        Some(input) => vec![(*input).clone()],
        None => return Err("gnome.compile_resources: the second argument must be the resource file".to_string()),
    };
    let build_by_default = Object::Bool(VM::get_arg_bool(args, "build_by_default", true));
    let is_bundle = VM::get_arg_bool(args, "gresource_bundle", false);
    let is_exported = VM::get_arg_bool(args, "export", false);
    if VM::get_arg_bool(args, "install", false) {
        if !is_bundle {
            return Err("The install kwarg only applies to gresource bundles, see install_header".to_string());
        }
        if string(args, "install_dir").is_none() {
            return Err("gnome.compile_resources: \"install_dir\" keyword argument must be set when \"install\" is true.".to_string());
        }
    }
    if VM::get_arg_bool(args, "install_header", false) {
        if is_bundle {
            return Err("The install_header kwarg does not apply to gresource bundles".to_string());
        }
        if !is_exported {
            return Err("GResource header is installed yet export is not enabled".to_string());
        }
    }

    let mut directories: Vec<String> =
        VM::get_arg_string_array(args, "source_dir").iter().map(|directory| source_directory(vm, directory)).collect();
    let mut depends = Vec::new();
    for dependency in list(args, "dependencies") {
        match &dependency {
            Object::File(file) => directories.push(file.subdir.clone()),
            Object::CustomTarget(target) | Object::CustomTargetIndex(target, _) => {
                directories.push(target.subdir.clone());
                depends.push(dependency);
            }
            other => return Err(format!("gnome.compile_resources: \"dependencies\" cannot hold {}", other.type_name())),
        }
    }
    directories.push(source_directory(vm, ""));

    let mut command = vec![find_tool(vm, "glib-compile-resources")?, text("@INPUT@")];
    let mut seen = Vec::new();
    for directory in directories {
        let directory = if directory.is_empty() { ".".to_string() } else { directory };
        if !seen.contains(&directory) {
            command.extend([text("--sourcedir"), text(&directory)]);
            seen.push(directory);
        }
    }
    command.extend(options(args, &["c_name"]));
    if !is_exported {
        command.push(text("--internal"));
    }
    command.extend(texts(&["--generate", "--target", "@OUTPUT@"]));
    command.extend(list(args, "extra_args"));

    let (target_name, output) = if is_bundle {
        (format!("{name}_gresource"), format!("{name}.gresource"))
    } else {
        let language = ["c", "cpp"]
            .into_iter()
            .find(|language| vm.build_data.compilers.contains_key(*language))
            .ok_or("Compiling GResources into code is only supported in C and C++ projects")?;
        (format!("{name}_{language}"), format!("{name}.{language}"))
    };
    let with_depfile = [command.clone(), texts(&["--dependency-file", "@DEPFILE@"])].concat();
    let code = Target::new(&target_name, &[output.clone()], input.clone(), with_depfile)
        .with("depfile", text(&format!("{output}.d")))
        .with("depends", Object::Array(depends.clone()))
        .with("build_by_default", build_by_default.clone())
        .installed(vm, args, "install", "runtime")
        .add(vm)?;
    if is_bundle {
        return Ok(code);
    }
    let header = Target::new(&format!("{name}_h"), &[format!("{name}.h")], input, command)
        .with("depends", Object::Array(depends))
        .with("build_by_default", build_by_default)
        .installed(vm, args, "install_header", "devel")
        .add(vm)?;
    Ok(Object::Array(vec![code, header]))
}

fn compile_schemas(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let tool = find_tool(vm, "glib-compile-schemas")?;
    let output = if vm.current_subdir.is_empty() { ".".to_string() } else { vm.current_subdir.clone() };
    let name = match vm.current_subdir.as_str() {
        "" => "gsettings-compile".to_string(),
        subdir => format!("gsettings-compile-{}", subdir.replace('/', "_")),
    };
    let command = vec![tool, text("--targetdir"), text(&output), text(&source_directory(vm, ""))];
    Target::new(&name, &["gschemas.compiled".to_string()], Vec::new(), command)
        .with("depend_files", Object::Array(list(args, "depend_files")))
        .with("build_by_default", Object::Bool(VM::get_arg_bool(args, "build_by_default", true)))
        .add(vm)
}

fn gdbus_codegen(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let name = first_name(args, "gdbus_codegen")?;
    let mut inputs: Vec<Object> = VM::get_positional_args(args).iter().skip(1).map(|input| (*input).clone()).collect();
    inputs.extend(list(args, "sources"));
    let autocleanup = match string(args, "autocleanup").unwrap_or("default") {
        "default" => "all",
        kind @ ("all" | "none" | "objects") => kind,
        other => return Err(format!("gnome.gdbus_codegen: \"autocleanup\" must be one of all, none, objects, not {other}")),
    };

    let mut command = vec![find_tool(vm, "gdbus-codegen")?];
    command.extend(list(args, "extra_args"));
    command.extend(texts(&["--c-generate-autocleanup", autocleanup]));
    command.extend(options(args, &["interface_prefix"]));
    if let Some(namespace) = string(args, "namespace") {
        command.extend(texts(&["--c-namespace", namespace]));
    }
    if VM::get_arg_bool(args, "object_manager", false) {
        command.push(text("--c-generate-object-manager"));
    }
    // One annotation, or a list of them, each with three words.
    let annotations = list(args, "annotations");
    if annotations.len() % 3 != 0 {
        return Err("gnome.gdbus_codegen: \"annotations\" must be made up of 3 strings for ELEMENT, KEY, and VALUE".to_string());
    }
    for annotation in annotations.chunks(3) {
        command.push(text("--annotate"));
        command.extend(annotation.iter().cloned());
    }

    let build_by_default = Object::Bool(VM::get_arg_bool(args, "build_by_default", true));
    let target = |name: &str, outputs: &[String], words: &[&str]| {
        Target::new(name, outputs, inputs.clone(), [command.clone(), texts(words)].concat())
            .with("build_by_default", build_by_default.clone())
    };
    let code_name = format!("{name}.c");
    let header_name = format!("{name}.h");
    let code = target(&code_name, &[code_name.clone()], &["--body", "--output", "@OUTPUT@", "@INPUT@"]);
    let header = target(&header_name, &[header_name.clone()], &["--header", "--output", "@OUTPUT@", "@INPUT@"])
        .installed(vm, args, "install_header", "devel");
    let mut targets = vec![code, header];
    for (kind, option) in [("docbook", "--generate-docbook"), ("rst", "--generate-rst"), ("markdown", "--generate-md")] {
        let Some(prefix) = string(args, kind) else {
            continue;
        };
        // One file for each input.
        let outputs = inputs.iter().map(|input| Ok(format!("{prefix}-{}", file_name(input)?))).collect::<Result<Vec<_>, String>>()?;
        targets.push(target(
            &format!("{name}-{kind}"),
            &outputs,
            &["--output-directory", "@OUTDIR@", option, prefix, "@INPUT@"],
        ));
    }
    Ok(Object::Array(targets.into_iter().map(|target| target.add(vm)).collect::<Result<_, _>>()?))
}

/// The last part of the path of an input.
fn file_name(input: &Object) -> Result<String, String> {
    let path = match input {
        Object::String(path) => path,
        Object::File(file) => &file.path,
        Object::CustomTarget(target) => target.outputs.first().ok_or("A target without outputs cannot be an input")?,
        Object::CustomTargetIndex(target, index) => target.outputs.get(*index).ok_or("No such output")?,
        other => return Err(format!("{} cannot be an input here", other.type_name())),
    };
    Ok(path.rsplit('/').next().unwrap_or(path).to_string())
}

/// glib-mkenums writes to its standard output.
fn enums(vm: &VM, output: &str, inputs: Vec<Object>, command: Vec<Object>) -> Result<Target, String> {
    let command = [vec![find_tool(vm, "glib-mkenums")?], command].concat();
    Ok(Target::new(output, &[output.to_string()], inputs, command).with("capture", Object::Bool(true)))
}

fn mkenums(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let name = first_name(args, "mkenums")?;
    let sources = list(args, "sources");
    let command = options(args, &[
        "comments", "eprod", "fhead", "fprod", "ftail", "identifier_prefix", "symbol_prefix", "vhead", "vprod", "vtail",
    ]);
    // The template comes first in the inputs, right after its option.
    let from_template = |vm: &VM, template: &Object| {
        let output = file_name(template)?;
        let output = Path::new(&output).file_stem().map_or(output.clone(), |stem| stem.to_string_lossy().into_owned());
        let inputs = [vec![template.clone()], sources.clone()].concat();
        enums(vm, &output, inputs, [command.clone(), texts(&["--template", "@INPUT@"])].concat())
    };
    let header = match VM::get_arg_value(args, "h_template") {
        Some(template) => Some(from_template(vm, template)?.installed(vm, args, "install_header", "devel").add(vm)?),
        None => None,
    };
    let Some(template) = VM::get_arg_value(args, "c_template") else {
        return match header {
            Some(header) => Ok(Object::Array(vec![header])),
            None => enums(vm, &name, sources, [command, texts(&["@INPUT@"])].concat())?
                .installed(vm, args, "install_header", "devel")
                .add(vm),
        };
    };
    let depends = list(args, "depends").into_iter().chain(header.clone()).collect();
    let code = from_template(vm, template)?.with("depends", Object::Array(depends)).add(vm)?;
    Ok(Object::Array([Some(code), header].into_iter().flatten().collect()))
}

fn mkenums_simple(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let name = first_name(args, "mkenums_simple")?;
    let header_name = format!("{name}.h");
    let sources = list(args, "sources");
    let common = options(args, &["identifier_prefix", "symbol_prefix"]);
    let given = |name: &str| string(args, name).unwrap_or("");
    let function = given("function_prefix");
    let on_own_line = |text: &str| if text.is_empty() || text.ends_with('\n') { text.to_string() } else { format!("{text}\n") };

    let mut head = match given("body_prefix") {
        "" => String::new(),
        prefix => format!("{prefix}\n"),
    };
    head.push_str(&format!("#include \"{header_name}\"\n"));
    for source in &sources {
        let path = match source {
            Object::File(file) => {
                let absolute = |path: &str| Path::new("/").join(path);
                relative_path(&absolute(&join_paths(&[&file.subdir, &file.path])), &absolute(&vm.current_subdir))
            }
            Object::String(path) => path.clone(),
            other => return Err(format!("gnome.mkenums_simple: \"sources\" cannot hold {}", other.type_name())),
        };
        head.push_str(&format!("#include \"{path}\"\n"));
    }
    head.push_str("\n#define C_ENUM(v) ((gint) v)\n#define C_FLAGS(v) ((guint) v)\n");
    let file_comment = "\n/* enumerations from \"@basename@\" */\n";
    let code = [
        common.clone(),
        texts(&[
            "--fhead",
            &head,
            "--fprod",
            file_comment,
            "--vhead",
            &format!(
                "\nGType\n{function}@enum_name@_get_type (void)\n{{\n    static gsize gtype_id = 0;\n    static const G@Type@Value values[] = {{"
            ),
            "--vprod",
            "        { C_@TYPE@ (@VALUENAME@), \"@VALUENAME@\", \"@valuenick@\" },",
            "--vtail",
            "        { 0, NULL, NULL }\n    };\n    if (g_once_init_enter (&gtype_id)) {\n        GType new_type = g_@type@_register_static (g_intern_static_string (\"@EnumName@\"), values);\n        g_once_init_leave (&gtype_id, new_type);\n    }\n    return (GType) gtype_id;\n}",
            "@INPUT@",
        ]),
    ]
    .concat();
    let decorator = given("decorator");
    let header = [
        common,
        texts(&[
            "--fhead",
            &format!("#pragma once\n\n#include <glib-object.h>\n{}\nG_BEGIN_DECLS\n", on_own_line(given("header_prefix"))),
            "--fprod",
            file_comment,
            "--vhead",
            &format!(
                "{}{decorator}\nGType {function}@enum_name@_get_type (void);\n#define @ENUMPREFIX@_TYPE_@ENUMSHORT@ ({function}@enum_name@_get_type())",
                if decorator.is_empty() { "" } else { "\n" }
            ),
            "--ftail",
            "\nG_END_DECLS",
            "@INPUT@",
        ]),
    ]
    .concat();
    let code = enums(vm, &format!("{name}.c"), sources.clone(), code)?.add(vm)?;
    let header = enums(vm, &header_name, sources, header)?.installed(vm, args, "install_header", "devel").add(vm)?;
    Ok(Object::Array(vec![code, header]))
}

fn genmarshal(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let name = first_name(args, "genmarshal")?;
    let sources = list(args, "sources");
    if sources.is_empty() {
        return Err("gnome.genmarshal: \"sources\" must name a file".to_string());
    }
    if VM::get_arg_bool(args, "install_header", false) && string(args, "install_dir").is_none() {
        return Err("gnome.genmarshal: \"install_dir\" keyword argument must be set when \"install_header\" is true.".to_string());
    }
    let mut command = vec![find_tool(vm, "glib-genmarshal")?, text("--quiet")];
    command.extend(options(args, &["prefix"]));
    command.extend(list(args, "extra_args"));
    for option in ["internal", "nostdinc", "skip_source", "stdinc", "valist_marshallers"] {
        if VM::get_arg_bool(args, option, false) {
            command.push(text(&format!("--{}", option.replace('_', "-"))));
        }
    }
    command.extend(texts(&["--output", "@OUTPUT@"]));
    let target = |name: &str, output: &str, words: &[&str]| {
        Target::new(name, &[output.to_string()], sources.clone(), [command.clone(), texts(words)].concat())
            .with("depend_files", Object::Array(list(args, "depend_files")))
    };
    let header_name = format!("{name}.h");
    let header = target(&format!("{name}_h"), &header_name, &["--header", "@INPUT@", "--pragma-once"])
        .with("depends", Object::Array(list(args, "depends")))
        .installed(vm, args, "install_header", "devel")
        .add(vm)?;
    let code = target(&format!("{name}_c"), &format!("{name}.c"), &["--body", "@INPUT@", "--include-header", &header_name])
        .with("depends", Object::Array(list(args, "depends").into_iter().chain([header.clone()]).collect()))
        .add(vm)?;
    Ok(Object::Array(vec![code, header]))
}

fn gtkdoc_html_dir(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    Ok(Object::String(format!("share/gtk-doc/html/{}", first_name(args, "gtkdoc_html_dir")?)))
}

/// What to run after an installation that isn't a staged one.
fn post_install(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let prefix = crate::options::builtin_string(&vm.options, "prefix");
    let shared = join_paths(&[&prefix, &crate::options::builtin_string(&vm.options, "datadir")]);
    let mut scripts: Vec<(&[&str], Vec<String>)> = Vec::new();
    let is_wanted = |name: &str| VM::get_arg_bool(args, name, false);
    if is_wanted("glib_compile_schemas") {
        scripts.push((&["glib-compile-schemas"], vec![format!("{shared}/glib-2.0/schemas")]));
    }
    for directory in VM::get_arg_string_array(args, "gio_querymodules") {
        scripts.push((&["gio-querymodules"], vec![join_paths(&[&prefix, &directory])]));
    }
    let quiet = |options: &[&str], directory: &str| {
        options.iter().map(|option| option.to_string()).chain([format!("{shared}/{directory}")]).collect()
    };
    if is_wanted("gtk_update_icon_cache") {
        scripts.push((&["gtk4-update-icon-cache", "gtk-update-icon-cache"], quiet(&["-q", "-t", "-f"], "icons/hicolor")));
    }
    if is_wanted("update_desktop_database") {
        scripts.push((&["update-desktop-database"], quiet(&["-q"], "applications")));
    }
    if is_wanted("update_mime_database") {
        scripts.push((&["update-mime-database"], quiet(&[], "mime")));
    }
    for (names, arguments) in scripts {
        let found = names.iter().find_map(|name| match find_tool(vm, name) {
            Ok(Object::ExternalProgram(program)) if program.found => Some(program.path),
            _ => None,
        });
        let mut command = match found {
            Some(path) => vec![path],
            None => {
                eprintln!("WARNING: Program {} was not found, installation without DESTDIR will fail", names[0]);
                let message = format!("echo '{}: Executable was not found' >&2; exit 1", names[0]);
                vec!["/bin/sh".to_string(), "-c".to_string(), message]
            }
        };
        command.extend(arguments);
        let is_known = |script: &InstallScriptData| script.command == command && script.subproject == vm.subproject_name;
        if !vm.build_data.install_scripts.iter().any(is_known) {
            vm.build_data.install_scripts.push(InstallScriptData {
                command,
                skip_if_destdir: true,
                dry_run: false,
                install_tag: None,
                subproject: vm.subproject_name.clone(),
            });
        }
    }
    Ok(Object::None)
}
