/// CMake integration module: write_basic_package_version_file,
/// configure_package_config_file, subproject.
use crate::builtins::functions::resolved_file_path;
use crate::configure::{self, Format, Template, Values};
use crate::modules::fs::relative_path;
use crate::objects::*;
use crate::options::builtin_string;
use crate::vm::*;
use std::path::Path;

pub fn register(vm: &mut VM) {
    vm.method_registry.insert(
        (
            "module".to_string(),
            "cmake.write_basic_package_version_file".to_string(),
        ),
        cmake_write_basic_package_version_file,
    );
    vm.method_registry.insert(
        (
            "module".to_string(),
            "cmake.configure_package_config_file".to_string(),
        ),
        cmake_configure_package_config_file,
    );
    vm.method_registry.insert(
        ("module".to_string(), "cmake.subproject".to_string()),
        cmake_subproject,
    );
}

fn cmake_write_basic_package_version_file(
    vm: &mut VM,
    _obj: &Object,
    args: &[CallArg],
) -> Result<Object, String> {
    let name = VM::get_arg_str(args, "name", 0)
        .ok_or("cmake.write_basic_package_version_file: 'name' is required")?
        .to_string();
    let version = VM::get_arg_str(args, "version", 99)
        .map(|s| s.to_string())
        .or_else(|| vm.project.as_ref().map(|p| p.version.clone()))
        .unwrap_or_else(|| "0.0.0".to_string());
    let compatibility = VM::get_arg_str(args, "compatibility", 99)
        .unwrap_or("AnyNewerVersion")
        .to_string();
    let install_dir = package_dir(vm, args, &name);
    let arch_independent = VM::get_arg_bool(args, "arch_independent", false);

    let build_path = std::path::Path::new(&vm.build_root)
        .join(&vm.current_subdir)
        .join(format!("{}ConfigVersion.cmake", name));

    let content = match cmake_root(vm) {
        // CMake brings a template for each kind of compatibility.
        Some(root) => {
            let path = format!("{root}/Modules/BasicConfigVersion-{compatibility}.cmake.in");
            let template = std::fs::read_to_string(&path)
                .map_err(|_| format!("The installed CMake does not support the {compatibility} compatibility"))?;
            let values = Values::from([
                ("CVF_VERSION".to_string(), (Object::String(version), None)),
                ("CMAKE_SIZEOF_VOID_P".to_string(), (Object::Int(pointer_size(vm)?), None)),
                ("CVF_ARCH_INDEPENDENT".to_string(), (Object::Bool(arch_independent), None)),
            ]);
            Template::new(Format::Meson, &values).render(&template)?
        }
        None if compatibility == "AnyNewerVersion" => format!(
            r#"set(PACKAGE_VERSION "{version}")

if(PACKAGE_VERSION VERSION_LESS PACKAGE_FIND_VERSION)
  set(PACKAGE_VERSION_COMPATIBLE FALSE)
else()
  set(PACKAGE_VERSION_COMPATIBLE TRUE)
  if(PACKAGE_FIND_VERSION STREQUAL PACKAGE_VERSION)
    set(PACKAGE_VERSION_EXACT TRUE)
  endif()
endif()
"#
        ),
        None => return Err(format!("A version file with the {compatibility} compatibility needs CMake, which was not found")),
    };
    write_package_file(&build_path, &content, None)?;

    vm.build_data.install_data.push(InstallData {
        sources: vec![InstallSource::generated(&build_path)],
        install_dir,
        subproject: vm.subproject_name.clone(),
        ..InstallData::default()
    });

    Ok(Object::None)
}

/// Where a package's files go: `install_dir`, or `cmake/NAME` in `libdir`.
fn package_dir(vm: &VM, args: &[CallArg], name: &str) -> String {
    VM::get_arg_str(args, "install_dir", usize::MAX).map_or_else(
        || join_paths(&[&builtin_string(&vm.options, "libdir"), "cmake", name]),
        str::to_string,
    )
}

fn write_package_file(path: &Path, content: &str, template: Option<&Path>) -> Result<(), String> {
    let write = || {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        configure::write(&path.to_string_lossy(), content.as_bytes(), template.and_then(Path::to_str))
    };
    write().map_err(|e| format!("Could not write {}: {e}", path.display()))
}

/// The directory of CMake's own files.
fn cmake_root(vm: &VM) -> Option<String> {
    let private = Path::new(&vm.build_root).join("meson-private");
    std::fs::create_dir_all(&private).ok()?;
    let script = private.join("cmake_root.cmake");
    std::fs::write(&script, "message(\"${CMAKE_ROOT}\")\n").ok()?;
    let output = std::process::Command::new("cmake").arg("-P").arg(&script).output();
    let _ = std::fs::remove_file(&script);
    let output = output.ok().filter(|output| output.status.success())?;
    // message() writes to standard error.
    Some(String::from_utf8(output.stderr).ok()?.trim().to_string()).filter(|root| !root.is_empty())
}

/// The text for `@PACKAGE_INIT@`: it finds the prefix from where the file is.
fn package_init(vm: &VM, install_dir: &str, input_name: &str) -> String {
    let prefix = builtin_string(&vm.options, "prefix");
    let absolute = join_paths(&[&prefix, install_dir]);
    let to_prefix = relative_path(Path::new(&prefix), Path::new(&absolute));
    let mut text = format!(
        r#"
####### Expanded from \@PACKAGE_INIT\@ by configure_package_config_file() #######
####### Any changes to this file will be overwritten by the next CMake run ####
####### The input file was {input_name} ########

get_filename_component(PACKAGE_PREFIX_DIR "${{CMAKE_CURRENT_LIST_DIR}}/{to_prefix}" ABSOLUTE)
"#
    );
    let in_system_lib = ["/usr/lib/", "/usr/lib64/", "/lib/", "/lib64/"]
        .iter()
        .any(|dir| absolute.strip_prefix(dir).is_some_and(|rest| !rest.is_empty()));
    if in_system_lib {
        text.push_str(&format!(
            r#"
# Use original install prefix when loaded through a "/usr move"
# cross-prefix symbolic link such as /lib -> /usr/lib.
get_filename_component(_realCurr "${{CMAKE_CURRENT_LIST_DIR}}" REALPATH)
get_filename_component(_realOrig "{absolute}" REALPATH)
if(_realCurr STREQUAL _realOrig)
  set(PACKAGE_PREFIX_DIR "{prefix}")
endif()
unset(_realOrig)
unset(_realCurr)
"#
        ));
    }
    text.push_str(
        r#"
macro(set_and_check _var _file)
  set(${_var} "${_file}")
  if(NOT EXISTS "${_file}")
    message(FATAL_ERROR "File or directory ${_file} referenced by variable ${_var} does not exist !")
  endif()
endmacro()
####################################################################################
"#,
    );
    text
}

fn cmake_configure_package_config_file(
    vm: &mut VM,
    _obj: &Object,
    args: &[CallArg],
) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);

    let name = VM::get_arg_str(args, "name", 99)
        .ok_or("cmake.configure_package_config_file: 'name' is required")?
        .to_string();
    let input = match positional.first() {
        Some(Object::String(s)) => s.clone(),
        Some(Object::File(f)) => resolved_file_path(vm, f),
        _ => VM::get_arg_str(args, "input", 0)
            .ok_or("cmake.configure_package_config_file: 'input' is required")?
            .to_string(),
    };
    let install_dir = package_dir(vm, args, &name);
    let configuration = VM::get_arg_value(args, "configuration")
        .ok_or("cmake.configure_package_config_file: 'configuration' is required")?;
    let values = configure::values(configuration)?;

    let filename = format!("{}Config.cmake", name);
    let build_path = std::path::Path::new(&vm.build_root)
        .join(&vm.current_subdir)
        .join(&filename);

    // Read the input template and do basic substitution
    let input_path = if std::path::Path::new(&input).is_absolute() {
        std::path::PathBuf::from(&input)
    } else {
        std::path::Path::new(&vm.source_root)
            .join(&vm.current_subdir)
            .join(&input)
    };

    vm.add_definition_file(&input_path);
    let template = std::fs::read_to_string(&input_path)
        .map_err(|e| format!("Could not read input file {}: {e}", input_path.display()))?;
    let input_name = input_path.file_name().unwrap_or_default().to_string_lossy();
    let content = Template::new(Format::CmakeAt, &values)
        .replace_names(&template.replace("@PACKAGE_INIT@", &package_init(vm, &install_dir, &input_name)))?;
    write_package_file(&build_path, &content, Some(&input_path))?;

    vm.build_data.install_data.push(InstallData {
        sources: vec![InstallSource::generated(&build_path)],
        install_dir,
        subproject: vm.subproject_name.clone(),
        ..InstallData::default()
    });

    Ok(Object::None)
}

fn cmake_subproject(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let positional = VM::get_positional_args(args);
    let name = match positional.first() {
        Some(Object::String(s)) => s.clone(),
        _ => return Err("cmake.subproject: first arg must be subproject name".to_string()),
    };

    let required = VM::get_arg_bool(args, "required", true);
    let _options = VM::get_arg_value(args, "options").cloned();
    let _cmake_options = VM::get_arg_string_array(args, "cmake_options");

    // Check if subproject directory exists
    let subproject_dir = vm
        .project
        .as_ref()
        .map(|p| p.subproject_dir.clone())
        .unwrap_or_else(|| "subprojects".to_string());

    let subproject_path = std::path::Path::new(&vm.project_source_dir())
        .join(&subproject_dir)
        .join(&name);

    let cmake_lists = subproject_path.join("CMakeLists.txt");

    if cmake_lists.exists() {
        Ok(Object::Subproject(SubprojectData {
            name: name.clone(),
            version: String::new(),
            found: true,
            variables: std::collections::HashMap::new(),
        }))
    } else if required {
        Err(format!(
            "cmake.subproject: CMake project '{}' not found at '{}'",
            name,
            subproject_path.display()
        ))
    } else {
        Ok(Object::Subproject(SubprojectData {
            name,
            version: String::new(),
            found: false,
            variables: std::collections::HashMap::new(),
        }))
    }
}

fn pointer_size(vm: &VM) -> Result<i64, String> {
    let compiler = ["compiler_c", "compiler_cpp"].iter().find_map(|name| match vm.globals.get(*name) {
        Some(Object::Compiler(compiler)) => Some(compiler),
        _ => None,
    });
    let compiler = compiler.ok_or("Requires a C or C++ compiler to compute sizeof(void *).")?;
    crate::compilers::get_sizeof(compiler, "void *", &crate::check_args::CheckArgs::default())
}
