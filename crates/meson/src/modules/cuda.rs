/// CUDA helpers module: min_driver_version, nvcc_arch_flags, nvcc_arch_readable.
use crate::objects::*;
use crate::options::version_compare;
use crate::vm::*;
use std::collections::BTreeSet;

pub fn register(vm: &mut VM) {
    let methods: [(&str, MethodFn); 3] = [
        ("min_driver_version", min_driver_version),
        ("nvcc_arch_flags", nvcc_arch_flags),
        ("nvcc_arch_readable", nvcc_arch_readable),
    ];
    for (name, method) in methods {
        vm.method_registry.insert(("module".to_string(), format!("cuda.{name}")), method);
    }
}

/// The oldest driver for Linux that each toolkit works with, as its release notes say.
const DRIVERS: &[(&str, &str)] = &[
    ("13.0.2", "580.95.05"), ("13.0.1", "580.82.07"), ("13.0.0", "580.65.06"), ("12.9.1", "575.57.08"),
    ("12.9.0", "575.51.03"), ("12.8.1", "570.124.06"), ("12.8.0", "570.26"), ("12.6.3", "560.35.05"),
    ("12.6.1", "560.35.03"), ("12.6.0", "560.28.03"), ("12.5.1", "555.42.06"), ("12.5.0", "555.42.02"),
    ("12.4.1", "550.54.15"), ("12.4.0", "550.54.14"), ("12.3.1", "545.23.08"), ("12.3.0", "545.23.06"),
    ("12.2.2", "535.104.05"), ("12.2.1", "535.86.09"), ("12.2.0", "535.54.03"), ("12.1.0", "530.30.02"),
    ("12.0.1", "525.85.11"), ("12.0.0", "525.60.13"), ("11.8.0", "520.61.05"), ("11.7.1", "515.48.07"),
    ("11.7.0", "515.43.04"), ("11.6.1", "510.47.03"), ("11.6.0", "510.39.01"), ("11.5.0", "495.29.05"),
    ("11.4.3", "470.82.01"), ("11.4.1", "470.57.02"), ("11.4.0", "470.42.01"), ("11.3.0", "465.19.01"),
    ("11.2.1", "460.32.03"), ("11.2.0", "460.27.03"), ("11.1.1", "455.32"), ("11.1.0", "455.23"),
    ("11.0.3", "450.51.06"), ("11.0.2", "450.51.05"), ("11.0.1", "450.36.06"), ("10.2.89", "440.33"),
    ("10.1.105", "418.39"), ("10.0.130", "410.48"), ("9.2.148", "396.37"), ("9.2.88", "396.26"),
    ("9.1.85", "390.46"), ("9.0.76", "384.81"), ("8.0.61", "375.26"), ("8.0.44", "367.48"),
    ("7.5.16", "352.31"), ("7.0.28", "346.46"),
];

fn min_driver_version(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let [Object::String(version)] = VM::get_positional_args(args)[..] else {
        return Err("cuda.min_driver_version takes one argument, the version of the CUDA toolkit".to_string());
    };
    let driver = DRIVERS.iter().find(|(toolkit, _)| version_compare(version, &format!(">={toolkit}")));
    Ok(Object::String(driver.map_or("unknown", |(_, driver)| driver).to_string()))
}

fn nvcc_arch_flags(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let codes = architectures("nvcc_arch_flags", args)?;
    let flags = codes.iter().flat_map(|code| ["-gencode".to_string(), format!("arch=compute_{},code={}", code.compute, code.name())]);
    Ok(Object::Array(flags.map(Object::String).collect()))
}

fn nvcc_arch_readable(_vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let codes = architectures("nvcc_arch_readable", args)?;
    Ok(Object::Array(codes.iter().map(|code| Object::String(code.name())).collect()))
}

/// Code that nvcc makes: for one architecture, or in a form that the driver compiles.
struct Code {
    compute: String,
    /// None for the form that the driver compiles.
    machine: Option<String>,
}

impl Code {
    fn name(&self) -> String {
        match &self.machine {
            Some(machine) => format!("sm_{machine}"),
            None => format!("compute_{}", self.compute),
        }
    }
}

/// What a version of the toolkit can make code for.
struct Toolkit {
    known: Vec<&'static str>,
    common: Vec<&'static str>,
    lowest: &'static str,
    /// The first that is too new.
    limit: Option<&'static str>,
}

impl Toolkit {
    fn of_version(version: &str) -> Self {
        let from = |first: &str| version_compare(version, &format!(">={first}"));
        let mut kit = Self { known: Vec::new(), common: vec!["3.0", "3.5", "5.0"], lowest: "2.0", limit: None };
        if !from("12.0") {
            kit.known.extend(["Fermi", "Kepler"]);
        }
        if !from("13.0") {
            kit.known.push("Maxwell");
            if from("7.0") {
                kit.known.extend(["Kepler+Tegra", "Kepler+Tesla", "Maxwell+Tegra"]);
                kit.common.push("5.2");
            } else {
                kit.limit = Some("5.2");
            }
            if from("7.0") && !from("8.0") {
                kit.common.push("5.2+PTX");
                kit.limit = Some("6.0");
            }
            if from("8.0") {
                kit.known.extend(["Pascal", "Pascal+Tegra"]);
                kit.common.extend(["6.0", "6.1"]);
            }
            if from("8.0") && !from("9.0") {
                kit.common.push("6.1+PTX");
                kit.limit = Some("7.0");
            }
            if from("9.0") {
                kit.known.extend(["Volta", "Xavier"]);
                kit.common.push("7.0");
                kit.lowest = "3.0";
            }
            if from("9.0") && !from("10.0") {
                kit.common.push("7.2+PTX");
                kit.limit = Some("8.0");
            }
        }
        if from("10.0") {
            kit.known.push("Turing");
            kit.common.push("7.5");
        }
        if from("10.0") && !from("11.0") {
            kit.common.push("7.5+PTX");
            kit.limit = Some("8.0");
        }
        if from("11.0") {
            kit.known.push("Ampere");
            kit.common.push("8.0");
            kit.lowest = "3.5";
        }
        if from("11.0") && !from("11.1") {
            kit.common.push("8.0+PTX");
            kit.limit = Some("8.6");
        }
        if from("11.1") {
            kit.common.push("8.6");
        }
        if from("11.1") && !from("11.8") {
            kit.common.push("8.6+PTX");
            kit.limit = Some("8.7");
        }
        if from("11.8") {
            kit.known.extend(["Orin", "Lovelace", "Hopper"]);
            kit.common.extend(["8.9", "9.0", "9.0+PTX"]);
            kit.limit = (!from("12")).then_some("9.1");
        }
        if from("12.0") {
            kit.lowest = "5.0";
            kit.limit = (!from("13")).then_some("10.0");
        }
        if from("12.8") {
            kit.known.push("Blackwell");
            kit.common.extend(["10.0", "12.0"]);
            if !from("13") {
                kit.common.push("10.1");
                kit.limit = Some("12.1");
            }
        }
        if from("12.9") {
            kit.common.extend(["10.3", "12.1"]);
        }
        if from("13.0") {
            kit.common.push("11.0");
            kit.lowest = "7.5";
            kit.limit = (!from("14")).then_some("12.1");
        }
        kit
    }

    fn takes(&self, architecture: &str) -> bool {
        !version_compare(architecture, &format!("<{}", self.lowest)) && !self.is_too_new(architecture)
    }

    fn is_too_new(&self, architecture: &str) -> bool {
        self.limit.is_some_and(|limit| version_compare(architecture, &format!(">={limit}")))
    }

    /// Those of the graphics cards in this machine, the too new ones as the newest that is known.
    fn detected(&self, architectures: &[String]) -> Vec<String> {
        let is_old = |architecture: &String| version_compare(architecture, &format!("<{}", self.lowest));
        let newest = self.common.last().copied().unwrap_or_default();
        architectures
            .iter()
            .filter(|architecture| !is_old(architecture))
            .map(|architecture| if self.is_too_new(architecture) { newest.to_string() } else { architecture.clone() })
            .collect()
    }
}

/// The names that stand for architectures: those to compile for, and those for the driver to compile.
fn named(name: &str, version: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match name {
        "Fermi" => (&["2.0", "2.1(2.0)"], &[]),
        "Kepler+Tegra" => (&["3.2"], &[]),
        "Kepler+Tesla" => (&["3.7"], &[]),
        "Kepler" => (&["3.0", "3.5"], &["3.5"]),
        "Maxwell+Tegra" => (&["5.3"], &[]),
        "Maxwell" => (&["5.0", "5.2"], &["5.2"]),
        "Pascal" => (&["6.0", "6.1"], &["6.1"]),
        "Pascal+Tegra" => (&["6.2"], &[]),
        "Volta" => (&["7.0"], &["7.0"]),
        "Xavier" => (&["7.2"], &[]),
        "Turing" => (&["7.5"], &["7.5"]),
        "Ampere" if version_compare(version, ">=11.1") => (&["8.0", "8.6"], &["8.6"]),
        "Ampere" => (&["8.0"], &["8.0"]),
        "Orin" => (&["8.7"], &[]),
        "Lovelace" => (&["8.9"], &["8.9"]),
        "Hopper" => (&["9.0"], &["9.0"]),
        "Blackwell" => (&["10.0"], &["10.0"]),
        _ => return None,
    })
}

/// `8.6`, or `2.1(2.0)` where the code for one runs on another.
fn numbers(architecture: &str) -> Option<(&str, Option<&str>)> {
    let is_number = |text: &str| {
        text.split_once('.').is_some_and(|(major, minor)| {
            !major.is_empty() && minor.len() == 1 && major.bytes().chain(minor.bytes()).all(|byte| byte.is_ascii_digit())
        })
    };
    let (machine, compute) = match architecture.strip_suffix(')') {
        Some(both) => both.split_once('(').map(|(machine, compute)| (machine, Some(compute)))?,
        None => (architecture, None),
    };
    (is_number(machine) && compute.is_none_or(is_number)).then_some((machine, compute))
}

/// Names can stand in one string, with blanks, commas or semicolons between them.
fn words(texts: &[String]) -> Vec<String> {
    texts
        .iter()
        .flat_map(|text| text.split([' ', '\t', '\r', '\n', ',', ';']))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

fn architectures(method: &str, args: &[CallArg]) -> Result<Vec<Code>, String> {
    const SPECIAL: &[&str] = &["All", "Common", "Auto"];
    let positional = VM::get_positional_args(args);
    let version = match positional.first() {
        Some(Object::String(version)) => version.clone(),
        Some(Object::Compiler(compiler)) if compiler.language == "cuda" => compiler.version.clone(),
        _ => return Err(format!("cuda.{method}: the first argument must be the version of the CUDA toolkit or its compiler")),
    };
    let given: Vec<String> = positional[1..].iter().map(|name| name.to_string_value()).collect();
    let given = words(&given);
    let detected = words(&VM::get_arg_string_array(args, "detected"));
    let is_special = |name: &String| SPECIAL.contains(&name.as_str());
    if given.len() > 1 && given.iter().any(is_special) || detected.iter().any(is_special) {
        return Err("The special architectures 'All', 'Common' and 'Auto' must appear alone, as a positional argument!".to_string());
    }

    let kit = Toolkit::of_version(&version);
    let of_kit = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
    let chosen = match given.first().map_or("Auto", String::as_str) {
        "All" => of_kit(&kit.known),
        "Common" => of_kit(&kit.common),
        "Auto" if detected.is_empty() => of_kit(&kit.common),
        "Auto" => kit.detected(&detected),
        _ => given,
    };

    let mut compiled = BTreeSet::new();
    let mut for_driver = BTreeSet::new();
    for name in &chosen {
        let (name, is_for_driver) = name.strip_suffix("+PTX").map_or((name.as_str(), false), |name| (name, true));
        if numbers(name).is_some() {
            compiled.insert(name);
            if is_for_driver {
                for_driver.insert(name);
            }
            continue;
        }
        let (binary, intermediate) = named(name, &version).ok_or(format!("Unknown CUDA Architecture Name {name}!"))?;
        compiled.extend(binary);
        if is_for_driver {
            for_driver.extend(if intermediate.is_empty() { binary } else { intermediate });
        }
    }
    let digits = |number: &str| number.replace('.', "");
    let compiled = compiled.into_iter().filter_map(numbers).filter(|(machine, _)| kit.takes(machine));
    let for_driver = for_driver.into_iter().filter_map(numbers).map(|(machine, compute)| compute.unwrap_or(machine));
    Ok(compiled
        .map(|(machine, compute)| Code { compute: digits(compute.unwrap_or(machine)), machine: Some(digits(machine)) })
        .chain(for_driver.filter(|compute| kit.takes(compute)).map(|compute| Code { compute: digits(compute), machine: None }))
        .collect())
}
